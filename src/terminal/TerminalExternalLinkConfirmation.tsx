import { useEffect, useRef, useState } from "react";

import { Button } from "../components/Button";
import { Icon } from "../components/Icon";
import { DialogActionStatus, DialogFrame } from "../components/dialogs/DialogFrame";
import { openExternalHttpUrl } from "../lib/externalUrl";
import { subscribeToTerminalExternalLinkRequests, type TerminalExternalLinkRequest } from "./terminalExternalLinkRequests";

export function TerminalExternalLinkConfirmationHost() {
  const [request, setRequest] = useState<TerminalExternalLinkRequest | null>(null);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  const revision = useRef(0);
  const submitting = useRef(false);

  useEffect(() => {
    const unsubscribe = subscribeToTerminalExternalLinkRequests(next => {
      // A new request invalidates completion from an older dismissed decision.
      revision.current++;
      submitting.current = false;
      setBusy(false);
      setMessage("");
      setRequest(next);
    });
    const lifetime = revision;
    return () => { lifetime.current++; unsubscribe(); };
  }, []);

  if (!request) return null;
  const close = () => {
    revision.current++;
    submitting.current = false;
    setBusy(false);
    setMessage("");
    setRequest(null);
  };
  const confirm = async () => {
    if (submitting.current) return;
    submitting.current = true;
    const attempt = ++revision.current;
    setBusy(true);
    setMessage("");
    try {
      if (!await openExternalHttpUrl(request.uri)) throw new Error();
      if (attempt === revision.current) setRequest(null);
    } catch {
      if (attempt === revision.current) setMessage("无法调用系统浏览器，请检查系统设置后重试");
    } finally {
      if (attempt === revision.current) { submitting.current = false; setBusy(false); }
    }
  };

  return <DialogFrame compact className="terminal-external-link-confirmation" title="打开链接？"
    subtitle={request.source === "osc8" ? "终端 OSC 8 链接请求" : "终端文本链接请求"} onClose={close}>
    <p className="confirm-copy">终端输出可能由远程主机或程序生成，请确认域名和路径可信。</p>
    <div className="terminal-external-link-target">
      <span>实际访问地址</span>
      <code title={request.uri}>{request.uri}</code>
    </div>
    <footer className="terminal-link-actions">
      <DialogActionStatus message={message}/>
      <div className="terminal-link-choices">
        <Button variant="danger" onClick={close}>取消</Button>
        <Button variant="primary" disabled={busy} loading={busy} onClick={() => void confirm()}><Icon name="externalLink" size={14}/>{busy ? "正在打开…" : "外部浏览器打开"}</Button>
      </div>
    </footer>
  </DialogFrame>;
}
