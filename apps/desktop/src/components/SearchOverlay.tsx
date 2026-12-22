import { useState, useEffect, useRef, useCallback } from "react";
import {
  Search,
  ClipboardList,
  Globe,
  Terminal,
} from "lucide-react";
import { convertFileSrc } from "@tauri-apps/api/core";
import {
  searchAll,
  executeSearchResult,
  pasteAfterHide,
  getSettings,
} from "../services/api";
import { useTranslation } from "../hooks/useTranslation";
import { formatClipboardTime, translateError } from "../services/i18n";
import type { SearchResult, SearchScope } from "../types";

const IMAGE_EXT_RE = /\.(png|jpg|jpeg|ico|bmp|gif|svg)$/i;
function hasImageExt(p: string | null | undefined): boolean { return !!p && IMAGE_EXT_RE.test(p); }

interface Props {
  defaultScope?: SearchScope;
}

const typeIcons: Record<string, typeof ClipboardList> = {
  clipboard: ClipboardList,
  quick_link: Globe,
  app_shortcut: Terminal,
};

function formatSubtitle(item: SearchResult, t: ReturnType<typeof useTranslation>): string {
  if (item.clipboard_type) {
    return t('search.subtitle.clipboard', { content_type: t(`clipboard.type.${item.clipboard_type}`) });
  }
  return item.subtitle;
}

export default function SearchOverlay({
                                        defaultScope: propScope,
                                      }: Props) {
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<SearchResult[]>([]);
  const [selectedIndex, setSelectedIndex] = useState(0);
  const [loading, setLoading] = useState(false);
  const [defaultScope, setDefaultScope] = useState<SearchScope>(propScope ?? "all");
  const inputRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLDivElement>(null);
  const lastPointerPosRef = useRef<{ x: number; y: number } | null>(null);
  const isKeyboardNavRef = useRef(false);
  const searchTimeout = useRef<ReturnType<typeof setTimeout>>();
  const [error, setError] = useState<string | null>(null);
  const t = useTranslation();

  // 加载设置中的默认搜索范围
  useEffect(() => {
    getSettings()
        .then((s) => setDefaultScope(s.search.default_scope))
        .catch(() => {});
  }, []);

  const doSearch = useCallback(
      async (q: string) => {
        setLoading(true);
        setError(null);
        try {
          const res = await searchAll(q, defaultScope);
          isKeyboardNavRef.current = false;
          setResults(res);
          setSelectedIndex(0);
          if (listRef.current) {
            listRef.current.scrollTop = 0;
          }
        } catch (error) {
          setError(translateError(error, 'api.search.search_failed'));
        } finally {
          setLoading(false);
        }
      },
      [defaultScope],
  );

  useEffect(() => {
    doSearch("");
  }, [doSearch]);

  useEffect(() => {
    if (searchTimeout.current) clearTimeout(searchTimeout.current);
    searchTimeout.current = setTimeout(() => doSearch(query), 150);
    return () => {
      if (searchTimeout.current) clearTimeout(searchTimeout.current);
    };
  }, [query, doSearch]);

  useEffect(() => {
    inputRef.current?.focus();
  }, []);

  useEffect(() => {
    if (!isKeyboardNavRef.current) return;
    if (selectedIndex === 0) {
      if (listRef.current) {
        listRef.current.scrollTop = 0;
      }
      return;
    }
    listRef.current
        ?.querySelector("[data-selected]")
        ?.scrollIntoView({ block: "nearest" });
  }, [selectedIndex]);

  // 仅当指针坐标真实位移时才切换选中项，避免重绘/滚动时静止光标触发伪事件
  const handleItemMouseMove = (e: React.MouseEvent, idx: number) => {
    const last = lastPointerPosRef.current;
    if (!last) {
      lastPointerPosRef.current = { x: e.clientX, y: e.clientY };
      return;
    }
    if (last.x === e.clientX && last.y === e.clientY) {
      return;
    }
    lastPointerPosRef.current = { x: e.clientX, y: e.clientY };
    isKeyboardNavRef.current = false;
    if (selectedIndex !== idx) {
      setSelectedIndex(idx);
    }
  };

  const handleKeyDown = async (e: React.KeyboardEvent) => {
    if (e.key === "ArrowDown") {
      e.preventDefault();
      isKeyboardNavRef.current = true;
      setSelectedIndex((i) => Math.min(i + 1, Math.max(0, flatResults.length - 1)));
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      isKeyboardNavRef.current = true;
      setSelectedIndex((i) => Math.max(i - 1, 0));
    } else if (e.key === "Enter") {
      e.preventDefault();
      await executeSelected();
    }
  };

  const executeClipboardPaste = async (item: SearchResult) => {
    if (!item) return;
    try {
      if (item.result_type === "clipboard") {
        await pasteAfterHide(() => executeSearchResult(item.id, item.result_type, true));
      } else {
        // 非剪切板项：正常执行
        await executeSearchResult(item.id, item.result_type, false);
      }
    } catch (error) {
      setError(translateError(error, 'api.search.execute_failed'));
    }
  };

  const executeSelected = async () => {
    const item = flatResults[selectedIndex];
    if (!item) return;
    await executeClipboardPaste(item);
  };

  // Group results by type, clipboard always last
  const typeOrder = ["app_shortcut", "quick_link", "clipboard"];
  const grouped = results.reduce<Record<string, SearchResult[]>>((acc, r) => {
    const key = r.result_type;
    if (!acc[key]) acc[key] = [];
    acc[key].push(r);
    return acc;
  }, {});

  const sortedGroupEntries = Object.entries(grouped).sort(
      (a, b) => typeOrder.indexOf(a[0]) - typeOrder.indexOf(b[0]),
  );

  // 构建展示顺序的扁平列表，确保视觉选中与执行取到的是同一项
  const flatResults = sortedGroupEntries.flatMap(([, items]) => items);

  // Compute flat index for selected item
  let flatIndex = -1;

  return (
      <div className="flex flex-col h-full bg-background">
        {/* Search Input */}
        <div className="px-4 pt-4 pb-3">
          <div className="flex items-center gap-3 px-4 py-3.5 rounded-2xl bg-card border border-border shadow-sm transition-shadow duration-150 has-[:focus]:shadow-md has-[:focus]:border-primary">
            <Search className="w-5 h-5 text-muted shrink-0" />
            <input
                ref={inputRef}
                className="flex-1 bg-transparent text-base outline-none focus-visible:outline-none border-0 p-0 text-foreground placeholder:text-muted"
                placeholder={t('search.placeholder')}
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                onKeyDown={handleKeyDown}
            />
            <span className="text-[11px] text-muted px-2 py-1 rounded-lg bg-surface/60">
            {t('search.hint.close')}
          </span>
          </div>
        </div>

        {/* Loading / Error */}
        {loading && <div className="px-5 py-3 text-sm text-muted">{t('search.loading')}</div>}
        {error && <div role="alert" className="px-5 py-3 text-sm text-danger">{error}</div>}

        {/* Empty state */}
        {!loading && !error && results.length === 0 && (
            <div className="flex-1 flex items-center justify-center text-muted text-sm">
              {query ? t('search.no_results') : t('search.empty')}
            </div>
        )}

        {/* Results */}
        {results.length > 0 && (
            <div ref={listRef} className="flex-1 overflow-y-auto px-3 py-2 space-y-2">
              {sortedGroupEntries.map(([type, items]) => (
                  <div key={type}>
                    <div className="flex items-center gap-2 px-2 py-2 text-xs text-muted font-medium">
                      {t(`search.type.${type}`)}
                      <span className="text-xs">({items.length})</span>
                    </div>
                    {items.map((item) => {
                      flatIndex++;
                      const Icon = typeIcons[type] || Search;
                      const idx = flatIndex;
                      const isSelected = idx === selectedIndex;

                      return (
                          <div
                              key={`${item.id}-${type}`}
                              data-selected={isSelected || undefined}
                              className={`flex items-center gap-3 px-3 py-2.5 rounded-lg cursor-pointer transition-colors ${
                                  isSelected
                                      ? "bg-primary text-white border border-transparent"
                                      : "border border-transparent"
                              }`}
                              onClick={() => {
                                executeClipboardPaste(item);
                              }}
                              onDoubleClick={() => {
                                if (item.result_type === "clipboard") {
                                  executeClipboardPaste(item);
                                }
                              }}
                              onMouseMove={(e) => handleItemMouseMove(e, idx)}
                          >
                            {item.icon_path && hasImageExt(item.icon_path) ? (
                                <img
                                    src={convertFileSrc(item.icon_path)}
                                    alt=""
                                    className="w-5 h-5 shrink-0 object-contain rounded"
                                />
                            ) : (
                                <Icon
                                    className={`w-4 h-4 shrink-0 ${
                                        isSelected
                                            ? "text-white"
                                            : type === "clipboard"
                                                ? "text-primary"
                                                : type === "quick_link"
                                                    ? "text-accent"
                                                    : "text-success"
                                    }`}
                                />
                            )}
                            <div className="flex-1 min-w-0">
                              <div
                                  className={`text-sm truncate ${isSelected ? "text-white" : ""}`}
                              >
                                {item.clipboard_type === 'image' ? t('clipboard.image_alt') : item.title}
                              </div>
                              <div
                                  className={`text-xs truncate ${isSelected ? "text-white/70" : "text-muted"}`}
                              >
                                {formatSubtitle(item, t)}
                              </div>
                            </div>
                            {item.clipboard_updated_at && (
                              <div className={`text-xs shrink-0 ${isSelected ? "text-white/70" : "text-muted"}`}>
                                {formatClipboardTime(item.clipboard_updated_at)}
                              </div>
                            )}
                          </div>
                      );
                    })}
                  </div>
              ))}
            </div>
        )}

        {/* Footer hint */}
        <div className="flex items-center gap-4 px-5 py-2.5 border-t border-border text-xs text-muted">
          <span>{t('search.hint.select')}</span>
          <span>{t('search.hint.execute')}</span>
          <span>{t('search.hint.close')}</span>
        </div>
      </div>
  );
}
