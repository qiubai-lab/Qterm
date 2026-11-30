import { useId, useRef, useState, type CSSProperties, type KeyboardEvent } from "react";
import { DEFAULT_FILE_BROWSER_FONT_SIZE, MAX_FILE_BROWSER_FONT_SIZE, MIN_FILE_BROWSER_FONT_SIZE, fileBrowserRowHeight, validFileBrowserFontSize } from "../../files/fileBrowserFontSize";
import { DEFAULT_TERMINAL_FONT_SIZE, MAX_TERMINAL_FONT_SIZE, MIN_TERMINAL_FONT_SIZE, validTerminalFontSize } from "../../terminal/terminalFontSize";
import { Button, IconButton } from "../Button";
import { Icon } from "../Icon";

const fontOptions = {
  terminalFontSize: { name: "终端", min: MIN_TERMINAL_FONT_SIZE, max: MAX_TERMINAL_FONT_SIZE, fallback: DEFAULT_TERMINAL_FONT_SIZE, valid: validTerminalFontSize },
  fileBrowserFontSize: { name: "文件管理", min: MIN_FILE_BROWSER_FONT_SIZE, max: MAX_FILE_BROWSER_FONT_SIZE, fallback: DEFAULT_FILE_BROWSER_FONT_SIZE, valid: validFileBrowserFontSize },
};
type FontField = keyof typeof fontOptions;
export type AppearanceFontDrafts = Record<FontField, string>;
const fontFields: FontField[] = ["terminalFontSize", "fileBrowserFontSize"];

export function AppearanceFontSizeSetting({ values, onChange, disabled }: {
  values: AppearanceFontDrafts;
  onChange: (field: FontField, value: string) => void;
  disabled: boolean;
}) {
  const [active, setActive] = useState<FontField>("terminalFontSize");
  const tabs = useRef<HTMLDivElement>(null);
  const id = useId();
  const option = fontOptions[active];
  const size = Number(values[active]);
  const valid = option.valid(size);
  const previewSize = valid ? size : option.fallback;
  const label = option.name + "字号";

  function moveTab(event: KeyboardEvent<HTMLButtonElement>) {
    let next: FontField;
    switch (event.key) {
      case "ArrowLeft":
      case "ArrowRight": next = active === "terminalFontSize" ? "fileBrowserFontSize" : "terminalFontSize"; break;
      case "Home": next = "terminalFontSize"; break;
      case "End": next = "fileBrowserFontSize"; break;
      default: return;
    }
    event.preventDefault();
    setActive(next);
    tabs.current?.querySelector<HTMLButtonElement>(`[data-field="${next}"]`)?.focus();
  }

  return <section className="settings-font-card" aria-label="字号设置">
    <div ref={tabs} className="settings-font-tabs connection-editor-tabs" role="tablist" aria-label="字号设置" data-active={active}>
      <span className="connection-editor-tab-indicator" aria-hidden="true"/>
      {fontFields.map(field => {
        const invalid = !fontOptions[field].valid(Number(values[field]));
        return <button key={field} type="button" role="tab" data-field={field} data-invalid={invalid || undefined}
          id={`${id}-${field}`} aria-controls={`${id}-panel`} aria-selected={active === field} tabIndex={active === field ? 0 : -1}
          aria-description={invalid ? "字号无效" : undefined} onClick={() => setActive(field)} onKeyDown={moveTab}>
          <Icon name={field === "terminalFontSize" ? "terminal" : "files"} size={13}/>{fontOptions[field].name}
        </button>;
      })}
    </div>
    <div className="settings-font-panel" id={`${id}-panel`} role="tabpanel" aria-labelledby={`${id}-${active}`}>
      <div className="settings-font-toolbar">
        <div className="settings-font-label">
          <label htmlFor={`${id}-size`}>{label}</label>
          <small id={`${id}-range`} data-invalid={!valid || undefined}>
            {valid ? `${option.min}–${option.max} px` : `请输入 ${option.min}–${option.max} 之间的整数`}
          </small>
        </div>
        <div className="settings-font-actions">
          <div className="settings-font-stepper">
            <IconButton label={`减小${label}`} disabled={disabled || previewSize <= option.min}
              onClick={() => onChange(active, String(previewSize - 1))}><Icon name="windowMinimize" size={13}/></IconButton>
            <div className="settings-font-value">
              <input id={`${id}-size`} type="number" min={option.min} max={option.max} step={1}
                value={values[active]} disabled={disabled} aria-invalid={!valid} aria-describedby={`${id}-range`}
                onChange={event => onChange(active, event.target.value)}/>
              <span aria-hidden="true">px</span>
            </div>
            <IconButton label={`增大${label}`} disabled={disabled || previewSize >= option.max}
              onClick={() => onChange(active, String(previewSize + 1))}><Icon name="plus" size={13}/></IconButton>
          </div>
          <Button size="compact" variant="quiet" aria-label={`恢复默认${label}`} disabled={disabled || size === option.fallback}
            onClick={() => onChange(active, String(option.fallback))}><Icon name="refresh" size={12}/>恢复默认</Button>
        </div>
      </div>
      <figure className="settings-font-preview" aria-label={`${option.name}预览`}>
        {active === "terminalFontSize" ? <samp style={{ fontSize: previewSize }}>
          <span className="settings-preview-command"><b>~</b> <em>$</em> echo "你好，Qterm"</span>
          <span>你好，Qterm</span>
        </samp> : <ul className="settings-preview-files" style={{ "--file-browser-font-size": `${previewSize}px`, gridAutoRows: fileBrowserRowHeight(previewSize) } as CSSProperties}>
          <li><span className="file-name"><Icon name="files" size={14}/><span>src</span></span><small>目录</small></li>
          <li><span className="file-name"><Icon name="file" size={14}/><span>README.md</span></span><small>2.4 KB</small></li>
        </ul>}
      </figure>
    </div>
  </section>;
}
