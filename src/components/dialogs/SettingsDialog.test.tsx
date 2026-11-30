import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { SettingsDialog } from "./SettingsDialog";
import { currentTerminalFontSize } from "../../terminal/terminalFontSize";
import { currentFileBrowserFontSize } from "../../files/fileBrowserFontSize";
import { currentGitFontSize } from "../../git/gitFontSize";
import { AppThemeProvider } from "../../app/theme/AppThemeProvider";

const mocks = vi.hoisted(() => ({
  getSettings: vi.fn(),
  selectConfigurationDirectory: vi.fn(),
  updateConfigurationDirectory: vi.fn(),
  updateSecuritySettings: vi.fn(),
  updateAppearanceSettings: vi.fn(),
  updateTerminalSettings: vi.fn(),
}));
vi.mock("../../lib/tauri/settings", () => mocks);

beforeEach(() => {
  mocks.getSettings.mockResolvedValue({
    general: storageLayout(),
    security: { credentialAutoLockAfterSeconds: 3600, terminalAutoLockAfterSeconds: null }, appearance: { theme: "dark" }, terminal: { remoteShellIntegrationEnabled: true, historyFreeBashEnabled: false }, warning: null,
  });
  mocks.updateConfigurationDirectory.mockImplementation(async ({ path }: { path: string }) => ({
    general: { ...storageLayout(), rootDirectory: path, dataDirectory: `${path}\\data`, deviceDirectory: `${path}\\device`, cacheDirectory: `${path}\\cache`, restartRequired: true },
    security: { credentialAutoLockAfterSeconds: 3600, terminalAutoLockAfterSeconds: null }, appearance: { theme: "dark" }, terminal: { remoteShellIntegrationEnabled: true, historyFreeBashEnabled: false }, warning: null,
  }));
  mocks.updateSecuritySettings.mockImplementation(async (security) => ({
    general: storageLayout(),
    security, appearance: { theme: "dark" }, terminal: { remoteShellIntegrationEnabled: true, historyFreeBashEnabled: false }, warning: null,
  }));
  mocks.updateAppearanceSettings.mockImplementation(async (appearance) => ({
    general: storageLayout(),
    security: { credentialAutoLockAfterSeconds: 3600, terminalAutoLockAfterSeconds: null },
    appearance,
    terminal: { remoteShellIntegrationEnabled: true, historyFreeBashEnabled: false },
    warning: null,
  }));
  mocks.updateTerminalSettings.mockImplementation(async (terminal) => ({
    general: storageLayout(),
    security: { credentialAutoLockAfterSeconds: 3600, terminalAutoLockAfterSeconds: null },
    appearance: { theme: "dark" },
    terminal: { remoteShellIntegrationEnabled: true, historyFreeBashEnabled: false, ...terminal },
    warning: null,
  }));
});
afterEach(() => { cleanup(); vi.clearAllMocks(); });

function storageLayout() {
  return {
    rootDirectory: "C:\\Users\\demo\\.qterm",
    defaultRootDirectory: "C:\\Users\\demo\\.qterm",
    activeRootDirectory: "C:\\Users\\demo\\.qterm",
    dataDirectory: "C:\\Users\\demo\\.qterm\\data",
    deviceDirectory: "C:\\Users\\demo\\.qterm\\device",
    cacheDirectory: "C:\\Users\\demo\\.qterm\\cache",
    restartRequired: false,
  };
}

function renderSettings(onClose = vi.fn(), onTerminalSettingsChanged = vi.fn()) {
  return render(<AppThemeProvider><SettingsDialog onClose={onClose} onTerminalSettingsChanged={onTerminalSettingsChanged}/></AppThemeProvider>);
}

describe("SettingsDialog", () => {
  it("places merge after the restart badge and disables it for a directory draft", async () => {
    const user = userEvent.setup();
    mocks.selectConfigurationDirectory.mockResolvedValue("D:\\other");
    renderSettings();
    const merge = await screen.findByRole("button", { name: "合并配置" });
    expect(merge.previousElementSibling).toHaveTextContent("重启后更新");
    expect(merge).toBeEnabled();
    await user.click(screen.getByRole("button", { name: "选择 Qterm 配置目录" }));
    expect(merge).toBeDisabled();
    expect(screen.getByRole("note")).toHaveTextContent("请先恢复当前目录或完成重启后再合并");
  });
  it("keeps navigation separate from the independently scrolling settings panel", async () => {
    renderSettings();
    const navigation = screen.getByRole("navigation", { name: "设置分类" });
    const navigationList = navigation.querySelector(".settings-nav-list");
    expect(navigationList).toHaveAttribute("data-active", "general");
    expect(navigation.querySelectorAll(".settings-nav-indicator")).toHaveLength(1);
    expect(within(navigation).getByRole("button", { name: /通用/ })).toHaveAttribute("aria-current", "page");
    expect(within(navigation).getByRole("button", { name: /安全/ })).not.toHaveAttribute("aria-current");
    expect(within(navigation).getByRole("button", { name: /高级/ })).not.toHaveAttribute("aria-current");
    await userEvent.click(within(navigation).getByRole("button", { name: /安全/ }));
    expect(navigationList).toHaveAttribute("data-active", "security");
    expect(navigation.querySelectorAll(".settings-nav-indicator")).toHaveLength(1);
    const securityPanel = await screen.findByRole("region", { name: "安全" });
    expect(securityPanel.querySelector(".settings-category-panel")).toHaveClass("settings-category-forward");
    expect(await within(securityPanel).findByRole("switch", { name: "启用凭证库有效期" })).toBeInTheDocument();
    expect(within(securityPanel).getByRole("switch", { name: "启用无操作后锁定终端" })).toBeInTheDocument();
    expect(within(securityPanel).queryByText(/Windows 锁屏/)).not.toBeInTheDocument();
    expect(within(securityPanel).getByRole("button", { name: "保存设置" })).toBeInTheDocument();

    await userEvent.click(within(navigation).getByRole("button", { name: /外观/ }));
    expect(screen.getByRole("region", { name: "外观" }).querySelector(".settings-category-panel")).toHaveClass("settings-category-backward");
  });

  it("separates configuration directory controls from the derived path overview", async () => {
    const user = userEvent.setup();
    mocks.selectConfigurationDirectory.mockResolvedValue("D:\\Qterm");
    renderSettings();

    const generalPanel = await screen.findByRole("region", { name: "通用" });
    expect(within(generalPanel).getByText("配置 Qterm 数据根目录与存储路径。")).toBeInTheDocument();
    expect(within(generalPanel).queryByRole("switch", { name: "OSC 7 终端目录跟踪" })).not.toBeInTheDocument();
    const directorySettings = await screen.findByRole("group", { name: "配置目录设置" });
    const pathOverview = screen.getByRole("group", { name: "配置路径" });
    const input = within(directorySettings).getByRole("textbox", { name: "Qterm 配置目录" });
    expect(input).toHaveValue("C:\\Users\\demo\\.qterm");
    expect(input).toHaveAttribute("readonly");
    expect(within(pathOverview).getByText("C:\\Users\\demo\\.qterm\\data")).toBeInTheDocument();
    expect(within(pathOverview).getByText("C:\\Users\\demo\\.qterm\\device")).toBeInTheDocument();
    expect(within(pathOverview).getByText("C:\\Users\\demo\\.qterm\\cache")).toBeInTheDocument();
    const chooseButton = within(directorySettings).getByRole("button", { name: "选择 Qterm 配置目录" });
    const resetButton = within(directorySettings).getByRole("button", { name: "恢复默认 Qterm 配置目录" });
    expect(chooseButton.querySelector('[data-icon="files"]')).not.toBeNull();
    expect(resetButton.querySelector('[data-icon="refresh"]')).not.toBeNull();
    await user.click(chooseButton);
    expect(mocks.selectConfigurationDirectory).toHaveBeenCalledWith("C:\\Users\\demo\\.qterm");
    expect(input).toHaveValue("D:\\Qterm");
    expect(within(pathOverview).getByText("D:\\Qterm\\data")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "保存设置" }));
    await waitFor(() => expect(mocks.updateConfigurationDirectory).toHaveBeenCalledWith({ path: "D:\\Qterm" }));
    const status = await screen.findByRole("status");
    expect(status).toHaveTextContent("重启 Qterm 后生效");
    expect(status.closest("footer")).not.toBeNull();
  });

  it("defaults remote directory integration on and confirms only when re-enabling it", async () => {
    const user = userEvent.setup();
    const onTerminalSettingsChanged = vi.fn();
    renderSettings(vi.fn(), onTerminalSettingsChanged);
    const navigation = screen.getByRole("navigation", { name: "设置分类" });
    const generalPanel = await screen.findByRole("region", { name: "通用" });
    expect(within(generalPanel).queryByRole("switch", { name: "OSC 7 终端目录跟踪" })).not.toBeInTheDocument();

    await user.click(within(navigation).getByRole("button", { name: /高级/ }));
    const advancedPanel = await screen.findByRole("region", { name: "高级" });
    const toggle = within(advancedPanel).getByRole("switch", { name: "OSC 7 终端目录跟踪" });
    expect(toggle).toBeChecked();
    expect(within(advancedPanel).queryByRole("button", { name: "保存设置" })).not.toBeInTheDocument();
    expect(screen.queryByRole("dialog", { name: "开启 OSC 7 终端目录跟踪" })).not.toBeInTheDocument();

    await user.click(toggle);
    await waitFor(() => expect(mocks.updateTerminalSettings).toHaveBeenCalledWith({ remoteShellIntegrationEnabled: false }));
    expect(onTerminalSettingsChanged).toHaveBeenLastCalledWith({ remoteShellIntegrationEnabled: false, historyFreeBashEnabled: false });
    expect(toggle).not.toBeChecked();
    expect(screen.getByRole("status")).toHaveTextContent("高级设置已保存。");

    await user.click(toggle);
    const confirmation = screen.getByRole("dialog", { name: "开启 OSC 7 终端目录跟踪" });
    expect(within(confirmation).getByText(/不会修改远程/)).toBeInTheDocument();
    expect(within(confirmation).getByText(/不保存命令输出或凭据/)).toBeInTheDocument();
    expect(within(confirmation).getByText(/自动重试一次.*普通终端连接/)).toBeInTheDocument();
    await user.click(within(confirmation).getByRole("button", { name: "取消" }));
    expect(toggle).not.toBeChecked();
    expect(mocks.updateTerminalSettings).toHaveBeenCalledTimes(1);

    await user.click(toggle);
    await user.click(within(screen.getByRole("dialog", { name: "开启 OSC 7 终端目录跟踪" })).getByRole("button", { name: "确认开启" }));
    await waitFor(() => expect(mocks.updateTerminalSettings).toHaveBeenLastCalledWith({ remoteShellIntegrationEnabled: true }));
    expect(onTerminalSettingsChanged).toHaveBeenLastCalledWith({ remoteShellIntegrationEnabled: true, historyFreeBashEnabled: false });
    expect(toggle).toBeChecked();
  });

  it("restores the default root while derived paths remain read-only", async () => {
    const user = userEvent.setup();
    mocks.selectConfigurationDirectory.mockResolvedValue("D:\\Custom");
    renderSettings();
    const input = await screen.findByRole("textbox", { name: "Qterm 配置目录" });
    await user.click(screen.getByRole("button", { name: "选择 Qterm 配置目录" }));
    expect(input).toHaveValue("D:\\Custom");
    await user.click(screen.getByRole("button", { name: "恢复默认 Qterm 配置目录" }));
    expect(input).toHaveValue("C:\\Users\\demo\\.qterm");
    expect(screen.queryByRole("textbox", { name: "核心数据目录" })).not.toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "设备数据目录" })).not.toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "缓存目录" })).not.toBeInTheDocument();
    expect(screen.queryByText(/当前加载/)).not.toBeInTheDocument();
    const note = screen.getByRole("note");
    expect(note).toHaveTextContent("不会迁移或覆盖旧文件");
    expect(note.querySelector('[data-icon="help"]')).not.toBeNull();
    expect(note.previousElementSibling).toHaveAttribute("aria-label", "配置目录设置");
    expect(note.nextElementSibling).toHaveAttribute("aria-label", "配置路径");
  });

  it("restores the build-specific development root supplied by the backend", async () => {
    const user = userEvent.setup();
    mocks.getSettings.mockResolvedValue({
      general: {
        ...storageLayout(),
        rootDirectory: "/tmp/custom-qterm",
        defaultRootDirectory: "/Users/demo/.qterm-dev",
      },
      security: { credentialAutoLockAfterSeconds: 3600, terminalAutoLockAfterSeconds: null },
      appearance: { theme: "dark" },
      terminal: { remoteShellIntegrationEnabled: true, historyFreeBashEnabled: false },
      warning: null,
    });
    renderSettings();

    const input = await screen.findByRole("textbox", { name: "Qterm 配置目录" });
    await user.click(screen.getByRole("button", { name: "恢复默认 Qterm 配置目录" }));

    expect(input).toHaveValue("/Users/demo/.qterm-dev");
    expect(screen.getByText("/Users/demo/.qterm-dev/data")).toBeInTheDocument();
    expect(screen.getByText("/Users/demo/.qterm-dev/device")).toBeInTheDocument();
    expect(screen.getByText("/Users/demo/.qterm-dev/cache")).toBeInTheDocument();
  });

  it("shows the new defaults and persists both independent lock policies", async () => {
    const user = userEvent.setup();
    renderSettings();
    await user.click(await screen.findByRole("button", { name: /安全/ }));
    expect(await screen.findByRole("switch", { name: "启用凭证库有效期" })).toBeChecked();
    expect(screen.getByRole("switch", { name: "启用无操作后锁定终端" })).not.toBeChecked();
    expect(screen.getByLabelText("凭证库有效期")).toHaveValue("3600");
    await user.click(screen.getByRole("switch", { name: "启用凭证库有效期" }));
    await user.click(screen.getByRole("switch", { name: "启用无操作后锁定终端" }));
    expect(screen.getByLabelText("凭证库有效期")).toBeDisabled();
    expect(screen.getByLabelText("终端空闲时长")).toHaveValue("900");
    await user.click(screen.getByRole("button", { name: "保存设置" }));
    await waitFor(() => expect(mocks.updateSecuritySettings).toHaveBeenCalledWith({ credentialAutoLockAfterSeconds: null, terminalAutoLockAfterSeconds: 900 }));
    expect(screen.getByRole("button", { name: "✓ 已保存" })).toBeInTheDocument();
  });

  it("places the timeout select before the right-aligned switch", async () => {
    renderSettings();
    await userEvent.click(await screen.findByRole("button", { name: /安全/ }));
    const controls = await screen.findByRole("group", { name: "凭证库有效期控制" });
    const select = within(controls).getByRole("combobox", { name: "凭证库有效期" });
    const toggle = within(controls).getByRole("switch", { name: "启用凭证库有效期" });
    expect(controls.firstElementChild).toBe(select);
    expect(controls.lastElementChild).toContainElement(toggle);
  });

  it("previews a preset and restores the persisted theme when closed", async () => {
    const user = userEvent.setup();
    const onClose = vi.fn();
    renderSettings(onClose);
    await user.click(await screen.findByRole("button", { name: /外观/ }));
    const light = screen.getByRole("radio", { name: /亮色/ });
    const dark = screen.getByRole("radio", { name: /深色/ });
    const cyberpunk = screen.getByRole("radio", { name: /赛博霓虹/ });
    expect(dark).toBeChecked();
    expect(dark.closest("label")?.querySelector(".settings-theme-check")).toHaveTextContent("✓");
    expect(light.closest("label")?.querySelector(".settings-theme-check")).toBeNull();
    expect(cyberpunk.closest("label")?.querySelector(".settings-theme-preview.cyberpunk")).not.toBeNull();
    await user.click(light);
    expect(light).toBeChecked();
    expect(light.closest("label")?.querySelector(".settings-theme-check")).toHaveTextContent("✓");
    expect(dark.closest("label")?.querySelector(".settings-theme-check")).toBeNull();
    expect(document.documentElement).toHaveAttribute("data-theme", "light");
    await user.click(screen.getByRole("button", { name: "关闭" }));
    expect(document.documentElement).toHaveAttribute("data-theme", "dark");
    expect(onClose).toHaveBeenCalledOnce();
  });

  it("previews valid sizes, preserves the draft across theme changes and commits only on save", async () => {
    const user = userEvent.setup();
    renderSettings();
    await user.click(await screen.findByRole("button", { name: /外观/ }));
    const input = screen.getByRole("spinbutton", { name: "终端字号" });
    const save = screen.getByRole("button", { name: "保存设置" });
    expect(input).toHaveValue(13);
    for (const value of ["", "9", "33", "12.5"]) {
      fireEvent.change(input, { target: { value } });
      expect(input).toHaveAttribute("aria-invalid", "true");
      expect(save).toBeDisabled();
    }
    fireEvent.change(input, { target: { value: "32" } });
    expect(screen.getByRole("figure", { name: "终端预览" }).querySelector("samp")).toHaveStyle({ fontSize: "32px" });
    expect(screen.getByRole("button", { name: "增大终端字号" })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "减小终端字号" }));
    expect(input).toHaveValue(31);
    await user.click(screen.getByRole("button", { name: "增大终端字号" }));
    expect(currentTerminalFontSize()).toBe(13);
    await user.click(screen.getByRole("radio", { name: /亮色/ }));
    expect(input).toHaveValue(32);
    await user.click(save);
    await waitFor(() => expect(currentTerminalFontSize()).toBe(32));
    expect(mocks.updateAppearanceSettings).toHaveBeenCalledWith({ theme: "light", terminalFontSize: 32 });
    await user.click(screen.getByRole("button", { name: "恢复默认终端字号" }));
    expect(input).toHaveValue(13);
    await user.click(screen.getByRole("button", { name: "关闭" }));
    expect(currentTerminalFontSize()).toBe(32);
  });

  it.each([
    ["终端", "终端字号", "终端预览", "10–32 px"],
    ["文件管理", "文件管理字号", "文件管理预览", "10–20 px"],
    ["Git", "Git 字号", "Git 差异预览", "10–20 px"],
  ])("labels the %s controls between the tabs and the preview", async (name, caption, previewName, range) => {
    const user = userEvent.setup();
    renderSettings();
    await user.click(await screen.findByRole("button", { name: /外观/ }));
    const tabs = screen.getByRole("tablist");
    await user.click(within(tabs).getByRole("tab", { name }));
    const panel = screen.getByRole("tabpanel", { name });
    const label = within(panel).getByText(caption, { selector: "label" });
    const input = within(panel).getByRole("spinbutton", { name: caption });
    const preview = within(panel).getByRole("figure", { name: previewName });

    expect(label).toBeVisible();
    expect(label).toHaveAttribute("for", input.id);
    expect(input).toHaveAccessibleDescription(range);
    expect(label.closest(".settings-font-toolbar")).toContainElement(input);
    expect(label.closest(".settings-font-toolbar")).toContainElement(within(panel).getByText(range));
    expect(tabs.compareDocumentPosition(panel) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(panel).not.toContainElement(tabs);
    expect(input.compareDocumentPosition(preview) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(preview).not.toContainElement(label);
  });

  it("switches preview tabs by keyboard, keeps three drafts, and resets each size independently", async () => {
    const user = userEvent.setup();
    renderSettings();
    await user.click(await screen.findByRole("button", { name: /外观/ }));
    const terminalTab = screen.getByRole("tab", { name: "终端" });
    const filesTab = screen.getByRole("tab", { name: "文件管理" });
    const save = screen.getByRole("button", { name: "保存设置" });
    const input = (name: string) => screen.getByRole("spinbutton", { name });
    fireEvent.change(input("终端字号"), { target: { value: "18" } });
    await user.click(terminalTab);
    await user.keyboard("{ArrowRight}");
    expect(filesTab).toHaveFocus();
    expect(filesTab).toHaveAttribute("aria-selected", "true");
    expect(terminalTab).toHaveAttribute("tabindex", "-1");
    expect(input("文件管理字号")).toHaveValue(11);
    fireEvent.change(input("文件管理字号"), { target: { value: "21" } });
    expect(input("文件管理字号")).toHaveAttribute("aria-invalid", "true");
    await user.keyboard("{Home}");
    expect(terminalTab).toHaveFocus();
    expect(filesTab).toHaveAccessibleDescription("字号无效");
    expect(input("终端字号")).toHaveValue(18);
    expect(save).toBeDisabled();
    await user.keyboard("{End}");
    expect(screen.getByRole("tab", { name: "Git" })).toHaveFocus();
    expect(input("Git 字号")).toHaveValue(11);
    fireEvent.change(input("Git 字号"), { target: { value: "18" } });
    expect(screen.getByText("retries = 3").closest(".settings-preview-diff")).toHaveStyle({ fontSize: "18px" });
    expect(currentGitFontSize()).toBe(11);
    await user.keyboard("{ArrowRight}");
    expect(terminalTab).toHaveFocus();
    await user.keyboard("{ArrowRight}");
    expect(input("文件管理字号")).toHaveValue(21);
    fireEvent.change(input("文件管理字号"), { target: { value: "20" } });
    const preview = within(screen.getByRole("tabpanel", { name: "文件管理" })).getByRole("figure", { name: "文件管理预览" });
    expect(within(preview).getByRole("list")).toHaveStyle({ "--file-browser-font-size": "20px", gridAutoRows: "36px" });
    expect(preview.querySelector('[data-icon="files"]')).toBeInTheDocument();
    expect(preview.querySelector('[data-icon="file"]')).toBeInTheDocument();
    expect(preview).toHaveTextContent("README.md");
    expect(preview).toHaveTextContent("2.4 KB");
    expect(currentFileBrowserFontSize()).toBe(11);
    await user.click(save);
    await waitFor(() => expect(currentFileBrowserFontSize()).toBe(20));
    expect(mocks.updateAppearanceSettings).toHaveBeenCalledWith({ theme: "dark", terminalFontSize: 18, fileBrowserFontSize: 20, gitFontSize: 18 });
    expect(currentGitFontSize()).toBe(18);
    await user.click(screen.getByRole("tab", { name: "Git" }));
    await user.click(screen.getByRole("button", { name: "恢复默认Git 字号" }));
    expect(input("Git 字号")).toHaveValue(11);
    await user.click(screen.getByRole("tab", { name: "Git" }));
    await user.keyboard("{ArrowLeft}");
    expect(filesTab).toHaveFocus();
    await user.click(screen.getByRole("button", { name: "恢复默认文件管理字号" }));
    expect(input("文件管理字号")).toHaveValue(11);
    await user.click(terminalTab);
    expect(input("终端字号")).toHaveValue(18);
    await user.click(screen.getByRole("button", { name: "关闭" }));
    expect(currentFileBrowserFontSize()).toBe(20);
    expect(currentTerminalFontSize()).toBe(18);
    expect(currentGitFontSize()).toBe(18);
  });

  it("persists the previewed preset and keeps it after closing", async () => {
    const user = userEvent.setup();
    renderSettings();
    await user.click(await screen.findByRole("button", { name: /外观/ }));
    await user.click(screen.getByRole("radio", { name: /赛博霓虹/ }));
    await user.click(screen.getByRole("button", { name: "保存设置" }));
    await waitFor(() => expect(mocks.updateAppearanceSettings).toHaveBeenCalledWith({ theme: "cyberpunk" }));
    await user.click(screen.getByRole("button", { name: "关闭" }));
    expect(document.documentElement).toHaveAttribute("data-theme", "cyberpunk");
  });

  it("restores the persisted preset when appearance saving fails", async () => {
    const user = userEvent.setup();
    mocks.updateAppearanceSettings.mockRejectedValueOnce(new Error("save failed"));
    renderSettings();
    await user.click(await screen.findByRole("button", { name: /外观/ }));
    await user.click(screen.getByRole("radio", { name: /亮色/ }));
    fireEvent.change(screen.getByRole("spinbutton", { name: "终端字号" }), { target: { value: "18" } });
    await user.click(screen.getByRole("tab", { name: "文件管理" }));
    fireEvent.change(screen.getByRole("spinbutton", { name: "文件管理字号" }), { target: { value: "19" } });
    await user.click(screen.getByRole("button", { name: "保存设置" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("save failed");
    expect(screen.getByRole("spinbutton", { name: "文件管理字号" })).toHaveValue(11);
    expect(currentFileBrowserFontSize()).toBe(11);
    await user.click(screen.getByRole("tab", { name: "终端" }));
    expect(screen.getByRole("spinbutton", { name: "终端字号" })).toHaveValue(13);
    expect(currentTerminalFontSize()).toBe(13);
    expect(document.documentElement).toHaveAttribute("data-theme", "dark");
  });

  it("surfaces safe-default fallback warnings", async () => {
    mocks.getSettings.mockResolvedValue({
      general: storageLayout(),
      security: { credentialAutoLockAfterSeconds: 3600, terminalAutoLockAfterSeconds: null }, appearance: { theme: "dark" }, terminal: { remoteShellIntegrationEnabled: true, historyFreeBashEnabled: false }, warning: "corrupt",
    });
    renderSettings();
    expect(await screen.findByRole("alert")).toHaveTextContent("不会覆盖原文件");
  });
});
