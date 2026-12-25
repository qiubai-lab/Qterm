//! Raster files only. A restored server draft is a reference to a file,
//! never an instruction to fetch a URL or immediately read a different file.
use super::Workbench;
use crate::ui::tool;
use gpui::{prelude::*, *};
use image::{DynamicImage, Frame, ImageDecoder, ImageFormat, ImageReader, Limits};
use qterm_protocol::files::{Entry, MAX_IMAGE_FILE_BYTES};
use std::{io::Cursor, sync::Arc};
use uuid::Uuid;

pub struct Preview {
    pub id: Uuid,
    pub entry: Entry,
    pub picture: Option<Picture>,
}
pub struct Picture {
    pub image: Arc<RenderImage>,
    size: (u32, u32),
}

pub fn supported(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| {
        matches!(
            ext.to_ascii_lowercase().as_str(),
            "png" | "jpg" | "jpeg" | "webp" | "gif"
        )
    })
}

fn decode(bytes: &[u8]) -> Result<Picture, String> {
    let invalid = "无法解码图片，请检查文件格式或大小";
    if bytes.len() as u64 > MAX_IMAGE_FILE_BYTES {
        return Err(invalid.into());
    }
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| invalid)?;
    if !matches!(
        reader.format(),
        Some(ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP | ImageFormat::Gif)
    ) {
        return Err("仅支持 PNG、JPEG、WebP 和 GIF".into());
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(96 * 1024 * 1024);
    reader.limits(limits);
    let decoder = reader.into_decoder().map_err(|_| invalid)?;
    let size = decoder.dimensions();
    if size.0 == 0
        || size.1 == 0
        || u64::from(size.0) * u64::from(size.1) > 16 * 1024 * 1024
        || decoder.total_bytes() > 96 * 1024 * 1024
    {
        return Err("图片尺寸过大，无法预览".into());
    }
    let raw = DynamicImage::from_decoder(decoder).map_err(|_| invalid)?;
    let mut pixels = if size.0.max(size.1) > 2048 {
        raw.thumbnail(2048, 2048).into_rgba8()
    } else {
        raw.into_rgba8()
    };
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2)
    }
    let image = Arc::new(RenderImage::new(vec![Frame::new(pixels)]));
    Ok(Picture { image, size })
}

impl Workbench {
    pub(super) fn preview_image(&mut self, id: &str, entry: Entry, cx: &mut Context<Self>) {
        if !supported(&entry.name) || entry.size > MAX_IMAGE_FILE_BYTES {
            self.message("仅可预览 25 MiB 以内的 PNG、JPEG、WebP 和 GIF 文件", cx);
            return;
        }
        let path = entry.path.clone();
        self.perform(
            id,
            cx,
            move |e| async move {
                let bytes = e.preview(path).await?;
                tokio::task::spawn_blocking(move || decode(&bytes))
                    .await
                    .map_err(|_| "解码任务失败")?
            },
            move |env, id, picture| {
                if let Some(state) = env.tools.get_mut(id).filter(|s| s.files.editor.is_none()) {
                    state.files.image = Some(Preview {
                        id: Uuid::new_v4(),
                        entry,
                        picture: Some(picture),
                    });
                }
            },
        )
    }

    pub fn release_images(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut next = std::collections::HashMap::new();
        if !self.env.locked {
            for t in self.env.tools.values() {
                if let Some(picture) = t.files.image.as_ref().and_then(|p| p.picture.as_ref()) {
                    next.insert(picture.image.id, picture.image.clone());
                }
            }
        }
        for (id, image) in self.images.drain() {
            if !next.contains_key(&id) {
                cx.drop_image(image, Some(window))
            }
        }
        self.images = next;
    }

    pub fn close_active_preview(&mut self, cx: &mut Context<Self>) -> bool {
        let id = self.env.active().to_owned();
        self.close_preview(&id, cx)
    }
    fn close_preview(&mut self, id: &str, cx: &mut Context<Self>) -> bool {
        let Some(state) = self.env.tools.get_mut(id) else {
            return false;
        };
        if state.files.image.is_none() {
            return false;
        }
        if state.running.is_none() {
            state.files.image = None;
            cx.notify();
        }
        true
    }

    pub(super) fn preview_view(
        &self,
        id: &str,
        preview: &Preview,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let close = id.to_owned();
        let again = id.to_owned();
        let entry = preview.entry.clone();
        let mut top = div()
            .flex()
            .items_center()
            .gap_1()
            .px_1()
            .h(px(34.))
            .flex_shrink_0()
            .border_b_1()
            .border_color(rgb(t.border))
            .child(
                tool(format!("close-img-{id}"), "back", "", t, false).on_click(cx.listener(
                    move |v, _, _, cx| {
                        v.close_preview(&close, cx);
                    },
                )),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(12.))
                    .child(entry.name.clone()),
            );
        let mut content = div()
            .flex_1()
            .relative()
            .min_h_0()
            .min_w_0()
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden();
        if let Some(picture) = &preview.picture {
            top = top.child(
                div()
                    .text_size(px(11.))
                    .text_color(rgb(t.muted))
                    .child(format!("{} × {}", picture.size.0, picture.size.1)),
            );
            content = content.child(
                img(picture.image.clone())
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(ObjectFit::Contain),
            )
        } else {
            content = content.child(
                div()
                    .text_color(rgb(t.muted))
                    .child("点击重新加载以查看图片"),
            )
        }
        top = top.child(
            tool(format!("reload-img-{id}"), "refresh", "重新加载", t, false).on_click(
                cx.listener(move |v, _, _, cx| v.preview_image(&again, entry.clone(), cx)),
            ),
        );
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(top)
            .child(content)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{Cursor, ImageFormat, decode, supported};
    #[test]
    fn file_names_do_not_authorize_markup_urls_or_other_formats() {
        assert!(supported("PHOTO.JPEG"));
        assert!(!supported("a.svg"));
        for bytes in [
            b"<svg/>".as_slice(),
            b"https://example.org/a.jpg",
            b"\x89PNG\r\n\x1a\n",
        ] {
            assert!(decode(bytes).is_err())
        }
    }
    #[test]
    fn rgba_is_swizzled_once_for_the_native_renderer() {
        let mut data = Cursor::new(Vec::new());
        let raw = image::RgbaImage::from_pixel(2, 1, image::Rgba([1, 2, 3, 255]));
        raw.write_to(&mut data, ImageFormat::Png).unwrap();
        let picture = decode(data.get_ref()).unwrap();
        assert_eq!(picture.size, (2, 1));
        assert_eq!(
            picture.image.as_bytes(0).unwrap(),
            [3, 2, 1, 255, 3, 2, 1, 255]
        );
    }
}
