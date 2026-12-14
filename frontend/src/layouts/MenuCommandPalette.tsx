import {
  CloseOutlined,
  EnterOutlined,
  SearchOutlined,
} from "@ant-design/icons";
import { Button, Empty, Input, Modal, Typography } from "antd";
import type { InputRef } from "antd";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import { useMenuDestinations } from "./useMenuDestinations";
import { t } from "../i18n";
import { renderMenuIcon } from "./icons";

import {
  type MenuDestination,
  normalizeSearchText,
} from "../app/menuDestinations";

export function MenuCommandPalette({
  open,
  onOpenChange,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const navigate = useNavigate();
  const location = useLocation();
  const inputRef = useRef<InputRef>(null);
  const [query, setQuery] = useState("");
  const [activeIndex, setActiveIndex] = useState(0);
  const destinations = useMenuDestinations();
  const normalizedQuery = normalizeSearchText(query);
  const filteredDestinations = useMemo(
    () =>
      normalizedQuery
        ? destinations.filter((item) =>
            item.searchText.includes(normalizedQuery),
          )
        : destinations,
    [destinations, normalizedQuery],
  );

  useEffect(() => {
    if (!open) {
      return;
    }

    setQuery("");
    setActiveIndex(
      Math.max(
        0,
        destinations.findIndex((item) => item.path === location.pathname),
      ),
    );
    const frame = window.requestAnimationFrame(() => inputRef.current?.focus());
    return () => window.cancelAnimationFrame(frame);
  }, [destinations, location.pathname, open]);

  const scrollActiveOptionIntoView = useCallback(
    (node: HTMLButtonElement | null) =>
      node?.scrollIntoView({ block: "nearest" }),
    [],
  );

  const close = () => onOpenChange(false);
  const openDestination = (destination?: MenuDestination) => {
    if (!destination) {
      return;
    }
    navigate(destination.path);
    close();
  };

  return (
    <Modal
      open={open}
      onCancel={close}
      footer={null}
      closable={false}
      width={640}
      className="menu-command-palette"
    >
      <div className="menu-command-search-row">
        <SearchOutlined aria-hidden />
        <Input
          ref={inputRef}
          value={query}
          variant="borderless"
          placeholder={t("输入交易码或菜单名称")}
          aria-label={t("搜索菜单")}
          aria-controls="menu-command-results"
          aria-expanded={open}
          role="combobox"
          onChange={(event) => {
            setQuery(event.target.value);
            setActiveIndex(0);
          }}
          onKeyDown={(event) => {
            if (event.key === "ArrowDown") {
              event.preventDefault();
              setActiveIndex((current) =>
                filteredDestinations.length
                  ? (current + 1) % filteredDestinations.length
                  : 0,
              );
            } else if (event.key === "ArrowUp") {
              event.preventDefault();
              setActiveIndex((current) =>
                filteredDestinations.length
                  ? (current - 1 + filteredDestinations.length) %
                    filteredDestinations.length
                  : 0,
              );
            } else if (
              event.key === "Enter" &&
              !event.nativeEvent.isComposing
            ) {
              event.preventDefault();
              openDestination(filteredDestinations[activeIndex]);
            } else if (event.key === "Escape") {
              event.preventDefault();
              close();
            }
          }}
        />
        <Button
          type="text"
          className="menu-command-close"
          aria-label={t("关闭菜单搜索")}
          icon={<CloseOutlined />}
          onClick={close}
        />
      </div>

      <div className="menu-command-section-head">
        <Typography.Text type="secondary">{t("菜单")}</Typography.Text>
        <Typography.Text type="secondary">
          {t("{0} 项", filteredDestinations.length)}
        </Typography.Text>
      </div>

      <div id="menu-command-results" className="menu-command-results">
        {filteredDestinations.length ? (
          filteredDestinations.map((destination, index) => {
            const active = index === activeIndex;
            return (
              <button
                key={destination.key}
                ref={active ? scrollActiveOptionIntoView : undefined}
                type="button"
                className={`menu-command-option${active ? " is-active" : ""}`}
                onMouseEnter={() => setActiveIndex(index)}
                onClick={() => openDestination(destination)}
              >
                <span className="menu-command-option-icon">
                  {renderMenuIcon(destination.icon)}
                </span>
                <span className="menu-command-option-copy">
                  <strong>{destination.label}</strong>
                </span>
                {active ? (
                  <EnterOutlined className="menu-command-enter" aria-hidden />
                ) : null}
              </button>
            );
          })
        ) : (
          <Empty
            className="menu-command-empty"
            image={Empty.PRESENTED_IMAGE_SIMPLE}
            description={t("没有匹配的菜单")}
          />
        )}
      </div>
    </Modal>
  );
}
