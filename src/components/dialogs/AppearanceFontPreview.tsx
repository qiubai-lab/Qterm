import type { CSSProperties } from "react";
import { fileBrowserRowHeight } from "../../files/fileBrowserFontSize";
import { Icon } from "../Icon";
import type { FontField } from "./appearanceFontSettings";

export function AppearanceFontPreview({ field, size }: { field: FontField; size: number }) {
  switch (field) {
    case "terminalFontSize":
      return <figure className="settings-font-preview" aria-label="终端预览">
        <samp style={{ fontSize: size }}>
          <span className="settings-preview-command"><b>~</b> <em>$</em> echo "你好，Qterm"</span>
          <span>你好，Qterm</span>
        </samp>
      </figure>;
    case "fileBrowserFontSize":
      return <figure className="settings-font-preview" aria-label="文件管理预览">
        <ul className="settings-preview-files" style={{ "--file-browser-font-size": `${size}px`, gridAutoRows: fileBrowserRowHeight(size) } as CSSProperties}>
          <li><span className="file-name"><Icon name="files" size={14}/><span>src</span></span><small>目录</small></li>
          <li><span className="file-name"><Icon name="file" size={14}/><span>README.md</span></span><small>2.4 KB</small></li>
        </ul>
      </figure>;
    case "gitFontSize":
      return <figure className="settings-font-preview" aria-label="Git 差异预览">
        <div className="settings-preview-diff" style={{ fontSize: size }}>
          <div><small>HEAD</small><code><span aria-hidden="true">1 −</span><del>retries = 2</del></code></div>
          <div><small>工作区</small><code><span aria-hidden="true">1 +</span><ins>retries = 3</ins></code></div>
        </div>
      </figure>;
  }
}
