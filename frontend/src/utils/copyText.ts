import { Input, Modal, message } from "antd";
import { createElement } from "react";
import { t } from "../i18n";

// The clipboard API is unavailable on some HTTP installations. Preserve
// existing focus and provide manual copy when the browser denies both APIs.
export async function copyText(text: string) {
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    const previous = document.activeElement;
    const field = document.createElement("textarea");
    field.value = text;
    field.readOnly = true;
    field.style.cssText =
      "position:fixed;inset:0;opacity:0;pointer-events:none";
    document.body.append(field);
    let copied = false;
    try {
      field.select();
      copied = document.execCommand("copy");
    } catch {
    } finally {
      field.remove();
      if (previous instanceof HTMLElement)
        previous.focus({ preventScroll: true });
    }
    if (!copied) {
      Modal.info({
        title: t("请手动复制"),
        content: createElement(Input.TextArea, {
          value: text,
          readOnly: true,
          autoSize: { maxRows: 6 },
          onFocus: (e) => e.target.select(),
        }),
        okText: t("关闭"),
      });
      return;
    }
  }
  message.success(t("已复制"));
}
