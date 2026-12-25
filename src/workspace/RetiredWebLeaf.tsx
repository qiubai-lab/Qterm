import type { PointerEvent } from "react";
import { BlockHeaderClose } from "./BlockHeaderClose";

interface Props {
  blockId: string;
  beginDrag: (event: PointerEvent<HTMLElement>, blockId: string) => void;
  close: (blockId: string) => void;
}

/** Preserve legacy layout identity without starting a browser, session or cache write. */
export function RetiredWebLeaf({ blockId, beginDrag, close }: Props) {
  return <section className="terminal-block" data-layout-block={blockId}>
    <header className="block-header" onPointerDown={event => beginDrag(event, blockId)}>
      <span>旧版网页窗口</span>
      <BlockHeaderClose label="关闭旧版网页窗口" onClose={() => close(blockId)}/>
    </header>
    <p className="confirm-copy">内嵌浏览器已移除。旧版网页数据保留在本机。</p>
  </section>;
}
