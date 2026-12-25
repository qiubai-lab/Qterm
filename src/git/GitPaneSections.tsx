import { useLayoutEffect, useRef, useSyncExternalStore } from "react";
import type { KeyboardEvent, MouseEvent, ReactNode, RefObject } from "react";

import { ExactTextArea } from "../components/ExactTextInput";
import { Icon } from "../components/Icon";
import { OverlayScrollArea } from "../components/scrollbars/OverlayScrollArea";
import { isElementOverflowing, useThemedTooltip } from "../components/useThemedTooltip";
import type { GitChange, GitSnapshot } from "@qterm/services/git";
import type { GitRuntime } from "../workspace/WorkspaceProvider";
import { currentGitFontSize, subscribeGitFontSize } from "./gitFontSize";
import { GitChangeList } from "./GitChangeList";
import { GitPrimaryActionButton } from "./GitPrimaryActionButton";
import { GitRepositoryTree } from "./GitRepositoryTree";
import type { GitRepositoryTreeNode } from "./gitRepositoryContext";
import type { GitPrimaryAction, GitPrimaryAlternativeAction } from "./gitPrimaryAction";
import type { GitRepositoryOverlay } from "./gitPaneTypes";

interface GitRepositorySectionProps {
  root: string | null;
  repositoryPath: string;
  snapshot: GitSnapshot | null;
  collapsed: boolean;
  disabled: boolean;
  updatingPath: string | null;
  remote: boolean;
  remoteReady: boolean;
  runtime?: GitRuntime;
  error: { code: string; message: string } | null;
  repositoryOverlay: GitRepositoryOverlay | null;
  repositoryNodes: GitRepositoryTreeNode[];
  activeRepositoryPath: string | null;
  onToggle: () => void;
  onFetch: (node: GitRepositoryTreeNode) => void;
  onOpenOverlay: (node: GitRepositoryTreeNode, kind: "branches" | "repositoryActions") => void;
  onShowChanges: (node: GitRepositoryTreeNode) => void;
  onRegisterBranchButton: (path: string, element: HTMLButtonElement | null) => void;
  onRegisterActionsButton: (path: string, element: HTMLButtonElement | null) => void;
  onSelectRepository: (node: GitRepositoryTreeNode) => void;
  onToggleRepository: (node: GitRepositoryTreeNode) => void;
  onInitializeSubmodule: (node: GitRepositoryTreeNode) => void;
}

export function GitRepositorySection({
  root,
  repositoryPath,
  snapshot,
  collapsed,
  disabled,
  updatingPath,
  remote,
  remoteReady,
  runtime,
  error,
  repositoryOverlay,
  repositoryNodes,
  activeRepositoryPath,
  onToggle,
  onFetch,
  onOpenOverlay,
  onShowChanges,
  onRegisterBranchButton,
  onRegisterActionsButton,
  onSelectRepository,
  onToggleRepository,
  onInitializeSubmodule,
}: GitRepositorySectionProps) {
  return <GitSection className="git-repository-section" title="存储库" meta={root ?? repositoryPath} collapsed={collapsed} onToggle={onToggle}>
    <div className="git-repository-card">
      {repositoryNodes.some((node) => node.snapshot) ? <GitRepositoryTree
        nodes={repositoryNodes}
        activePath={activeRepositoryPath}
        disabled={disabled}
        updatingPath={updatingPath}
        remoteReady={remoteReady}
        repositoryOverlay={repositoryOverlay}
        onSelect={onSelectRepository}
        onToggle={onToggleRepository}
        onInitialize={onInitializeSubmodule}
        onFetch={onFetch}
        onShowChanges={onShowChanges}
        onOpenOverlay={onOpenOverlay}
        onRegisterBranchButton={onRegisterBranchButton}
        onRegisterActionsButton={onRegisterActionsButton}
      /> : <div className="git-clean-state">正在读取仓库…</div>}
      {remote && runtime?.stale && <GitFeedback tone="warning" icon="disconnect" title="远程连接已断开" detail="当前内容可能已过期；重新连接后将自动刷新。"/>}
      {error && snapshot && <GitFeedback title="Git 操作失败" detail={`${error.message} · 已重新读取可用状态。`}/>}
    </div>
  </GitSection>;
}

interface GitChangesSectionProps {
  snapshot: GitSnapshot | null;
  collapsed: boolean;
  disabled: boolean;
  mergeInProgress: boolean;
  root: string | null;
  message: string;
  staged: GitChange[];
  unstaged: GitChange[];
  conflicts: GitChange[];
  mergeAbortButtonRef: RefObject<HTMLButtonElement | null>;
  primaryAction: GitPrimaryAction;
  onToggle: () => void;
  onMessageChange: (message: string) => void;
  onStageAll: () => void;
  onUnstageAll: () => void;
  onPrimaryAction: (action: GitPrimaryAction | GitPrimaryAlternativeAction) => void;
  onStage: (change: GitChange) => void;
  onPreviewChange: (change: GitChange) => void;
  onResolveConflict: (change: GitChange) => void;
  onUnstage: (change: GitChange) => void;
  selectedStagedPaths: ReadonlySet<string>;
  selectedUnstagedPaths: ReadonlySet<string>;
  onSelectStaged: (change: GitChange, index: number, event: MouseEvent<HTMLButtonElement>) => void;
  onSelectUnstaged: (change: GitChange, index: number, event: MouseEvent<HTMLButtonElement>) => void;
  onOpenStagedMenu: (change: GitChange, index: number, event: MouseEvent<HTMLElement> | KeyboardEvent<HTMLButtonElement>) => void;
  onOpenUnstagedMenu: (change: GitChange, index: number, event: MouseEvent<HTMLElement> | KeyboardEvent<HTMLButtonElement>) => void;
  onContinueMerge: () => void;
  onAbortMerge: () => void;
}

export function GitChangesSection({
  snapshot,
  collapsed,
  disabled,
  mergeInProgress,
  root,
  message,
  staged,
  unstaged,
  conflicts,
  mergeAbortButtonRef,
  primaryAction,
  onToggle,
  onMessageChange,
  onStageAll,
  onUnstageAll,
  onPrimaryAction,
  onStage,
  onPreviewChange,
  onResolveConflict,
  onUnstage,
  selectedStagedPaths,
  selectedUnstagedPaths,
  onSelectStaged,
  onSelectUnstaged,
  onOpenStagedMenu,
  onOpenUnstagedMenu,
  onContinueMerge,
  onAbortMerge,
}: GitChangesSectionProps) {
  const changeScrollRef = useRef<HTMLDivElement>(null);
  const messageRef = useRef<HTMLTextAreaElement>(null);
  const fontSize = useSyncExternalStore(subscribeGitFontSize, currentGitFontSize);
  useLayoutEffect(() => {
    const textarea = messageRef.current;
    if (!textarea) return;
    const styles = window.getComputedStyle(textarea);
    const lineHeight = Number.parseFloat(styles.lineHeight) || 16;
    const chrome = [styles.paddingTop, styles.paddingBottom, styles.borderTopWidth, styles.borderBottomWidth]
      .reduce((total, value) => total + (Number.parseFloat(value) || 0), 0);
    const minimumHeight = Math.max(28, Math.ceil(lineHeight + chrome));
    const maximumHeight = Math.min(92, Math.ceil(lineHeight * 5 + chrome));
    textarea.style.height = "auto";
    const contentHeight = Math.max(textarea.scrollHeight, minimumHeight);
    textarea.style.height = `${Math.min(contentHeight, maximumHeight)}px`;
    textarea.style.overflowY = contentHeight > maximumHeight ? "auto" : "hidden";
  }, [message, fontSize, primaryAction.showMessage]);
  return <GitSection className="git-changes-section" title={`更改${snapshot ? ` ${snapshot.changes.length}` : ""}`} collapsed={collapsed} onToggle={onToggle} actions={<>
    <button type="button" aria-label="暂存全部更改" title={mergeInProgress && conflicts.length > 0 ? "合并冲突需要逐项解决" : "暂存全部可记录更改"} disabled={disabled || !root || mergeInProgress && conflicts.length > 0 || !unstaged.some((change) => !change.submodule || change.submodule.commitChanged)} onClick={onStageAll}><Icon name="plus" size={12}/></button>
    <button type="button" aria-label="取消暂存全部更改" title="取消暂存全部" disabled={disabled || !root || staged.length === 0} onClick={onUnstageAll}><Icon name="clear" size={12}/></button>
  </>}>
    {mergeInProgress && <div className="git-merge-state" role="status">
      <Icon name="git" size={15}/>
      <div className="git-merge-state-copy"><strong>合并未完成</strong><span>{conflicts.length > 0 ? `${conflicts.length} 个冲突等待解决` : "冲突已解决，可以继续合并"}</span></div>
      <div className="git-merge-state-actions"><button type="button" className="secondary" disabled={disabled || conflicts.length > 0} onClick={onContinueMerge}>继续合并</button><button ref={mergeAbortButtonRef} type="button" className="danger" disabled={disabled} onClick={onAbortMerge}>中止合并</button></div>
    </div>}
    <div className="git-commit-box" data-action={primaryAction.kind}>
      {primaryAction.showMessage && <ExactTextArea ref={messageRef} aria-label="提交消息" rows={1} data-max-rows="5" value={message} maxLength={10_000} placeholder="提交消息" onChange={(event) => onMessageChange(event.target.value)}/>}
      <GitPrimaryActionButton key={`${primaryAction.kind}:${primaryAction.label}`} action={primaryAction} onAction={onPrimaryAction}/>
    </div>
    <OverlayScrollArea ref={changeScrollRef} className="git-change-scroll-area" viewportClassName="git-change-scroll" viewportProps={{ role: "group", "aria-label": "Git 更改" }}>
      {conflicts.length > 0 && <GitChangeList scrollContainerRef={changeScrollRef} title="冲突" changes={conflicts} actionLabel="解决冲突" actionIcon="mergeConflict" showActionText onAction={onResolveConflict}/>}
      {staged.length > 0 && <GitChangeList scrollContainerRef={changeScrollRef} title="暂存的更改" changes={staged} actionLabel="取消暂存" actionIcon="clear" onAction={onUnstage} onPreview={onPreviewChange} selectedPaths={selectedStagedPaths} onSelect={onSelectStaged} onOpenContextMenu={onOpenStagedMenu}/>}
      {unstaged.length > 0 && <GitChangeList scrollContainerRef={changeScrollRef} title="更改" changes={unstaged} actionLabel="暂存" actionIcon="plus" onAction={onStage} onPreview={onPreviewChange} selectedPaths={selectedUnstagedPaths} onSelect={onSelectUnstaged} onOpenContextMenu={onOpenUnstagedMenu}/>}
      {snapshot && snapshot.changes.length === 0 && <div className="git-clean-state"><Icon name="checkCircle" size={16}/>工作区干净</div>}
      {!snapshot && <div className="git-clean-state">正在读取仓库…</div>}
    </OverlayScrollArea>
  </GitSection>;
}

export function GitSection({ title, meta, collapsed, onToggle, actions, className = "", children }: {
  title: string;
  meta?: string | null;
  collapsed: boolean;
  onToggle: () => void;
  actions?: ReactNode;
  className?: string;
  children: ReactNode;
}) {
  return <section className={`git-section ${className}${collapsed ? " collapsed" : ""}`} data-collapsed={collapsed}>
    <header className="git-section-header"><button type="button" className="git-section-toggle" aria-expanded={!collapsed} onClick={onToggle}><Icon name="chevronDown" size={10}/><span className="git-section-title">{title}</span>{meta && <span className="git-section-meta" aria-hidden="true" title={meta}>{meta}</span>}</button>{actions && <div className="git-section-actions">{actions}</div>}</header>
    <div className="git-section-body" aria-hidden={collapsed} inert={collapsed || undefined}><div className="git-section-content">{children}</div></div>
  </section>;
}

export function GitEmpty({ icon, title, detail, action, secondary, onAction, onSecondary }: { icon: "git"; title: string; detail: string; action?: string; secondary?: string; onAction?: () => void; onSecondary?: () => void }) {
  return <div className="git-empty"><Icon name={icon} size={28}/><strong>{title}</strong><span>{detail}</span><div>{action && <button type="button" onClick={onAction}>{action}</button>}{secondary && <button type="button" className="secondary" onClick={onSecondary}>{secondary}</button>}</div></div>;
}

export function GitFeedback({ title, detail, tone = "error", icon = "alertCircle" }: { title: string; detail: string; tone?: "error" | "warning"; icon?: "alertCircle" | "disconnect" }) {
  const [detailRef, descriptionId, hideTooltip, showTooltip, tooltipSurface] = useThemedTooltip<HTMLSpanElement>({ tooltip: detail, shouldShow: isElementOverflowing });
  return <><div className="git-feedback" data-tone={tone} role="status" aria-live="polite" aria-atomic="true">
    <span className="git-feedback-icon"><Icon name={icon} size={13}/></span>
    <span className="git-feedback-copy"><strong>{title}</strong><span ref={detailRef} tabIndex={0} aria-describedby={descriptionId}
      onMouseEnter={showTooltip} onMouseLeave={hideTooltip} onFocus={showTooltip} onBlur={hideTooltip}
      onKeyDown={(event) => { if (event.key === "Escape") hideTooltip(); }}>{detail}</span></span>
  </div>{tooltipSurface}</>;
}
