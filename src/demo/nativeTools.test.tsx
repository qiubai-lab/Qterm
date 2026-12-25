import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { TerminalHeaderActions } from "../terminal/TerminalHeaderActions";

afterEach(cleanup);

it("keeps browser actions available but blocks native actions in the demo", () => {
  const native = vi.fn(); const split = vi.fn();
  render(<TerminalHeaderActions closeDisabled onClose={vi.fn()} actions={[
    { label: "打开终端文件夹", icon: "files", nativeOnly: true, onSelect: native },
    { label: "左右分割", icon: "splitHorizontal", onSelect: split },
  ]}/>);
  const button = screen.getByRole("button", { name: "打开终端文件夹" });
  expect(button).toBeDisabled();
  fireEvent.click(button);
  expect(native).toHaveBeenCalledTimes(0);
  fireEvent.click(screen.getByRole("button", { name: "左右分割" }));
  expect(split).toHaveBeenCalledOnce();
});
