import { useMemo, useState } from "react";
import type { Device } from "../lib/types";
import { deviceKey, ipToNumber, vendorOf, VENDOR_LABEL } from "../lib/types";

export type Column = {
  id: string;
  label: string;
  value: (d: Device) => string | number | undefined | null;
  render?: (d: Device) => React.ReactNode;
  numeric?: boolean;
  width?: string;
};

type Props = {
  devices: Device[];
  columns: Column[];
  filter: string;
  selectedKey: string | null;
  onSelect: (d: Device) => void;
  onOpen: (d: Device) => void;
  caption: string;
};

export function DeviceTable({ devices, columns, filter, selectedKey, onSelect, onOpen, caption }: Props) {
  const [sort, setSort] = useState<{ id: string; dir: 1 | -1 }>({ id: "ip", dir: 1 });

  const rows = useMemo(() => {
    const q = filter.trim().toLowerCase();
    const filtered = q
      ? devices.filter((d) => columns.some((c) => String(c.value(d) ?? "").toLowerCase().includes(q)) || (d.mac ?? "").toLowerCase().includes(q))
      : devices;
    const col = columns.find((c) => c.id === sort.id) ?? columns[0];
    return [...filtered].sort((a, b) => {
      if (col.id === "ip") return (ipToNumber(a.ip) - ipToNumber(b.ip)) * sort.dir;
      const va = col.value(a);
      const vb = col.value(b);
      if (va == null || va === "") return 1;
      if (vb == null || vb === "") return -1;
      if (typeof va === "number" && typeof vb === "number") return (va - vb) * sort.dir;
      return String(va).localeCompare(String(vb), "fr", { numeric: true }) * sort.dir;
    });
  }, [devices, columns, filter, sort]);

  return (
    <div className="table-wrap">
      <table className="devices">
        <caption className="sr-only">{caption}</caption>
        <thead>
          <tr>
            <th className="devices__dot" aria-label="Marque" />
            {columns.map((c) => {
              const active = sort.id === c.id;
              return (
                <th key={c.id} style={{ width: c.width }} aria-sort={active ? (sort.dir === 1 ? "ascending" : "descending") : "none"}>
                  <button type="button" className="sort" onClick={() => setSort({ id: c.id, dir: active ? (sort.dir === 1 ? -1 : 1) : 1 })}>
                    {c.label}
                    <span className="sort__arrow" aria-hidden="true">{active ? (sort.dir === 1 ? "↑" : "↓") : ""}</span>
                  </button>
                </th>
              );
            })}
            <th className="devices__actions"><span className="sr-only">Actions</span></th>
          </tr>
        </thead>
        <tbody>
          {rows.map((d) => {
            const key = deviceKey(d);
            return (
              <tr
                key={key}
                className="devices__row"
                aria-selected={selectedKey === key}
                tabIndex={0}
                onClick={() => onSelect(d)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" || e.key === " ") {
                    e.preventDefault();
                    onSelect(d);
                  }
                }}
              >
                <td className="devices__dot">{vendorOf(d) !== "other" && <span className={`dot dot--${vendorOf(d)}`} title={`Appareil ${VENDOR_LABEL[vendorOf(d)]}`} />}</td>
                {columns.map((c) => (
                  <td key={c.id} className={c.numeric ? "num" : undefined} title={c.value(d) != null && c.value(d) !== "" ? String(c.value(d)) : undefined}>
                    {c.render ? c.render(d) : c.value(d) != null && c.value(d) !== "" ? c.value(d) : <span className="na">—</span>}
                  </td>
                ))}
                <td className="devices__actions">
                  <button
                    type="button"
                    className="link-button"
                    onClick={(e) => {
                      e.stopPropagation();
                      onOpen(d);
                    }}
                  >
                    Ouvrir
                  </button>
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
      {rows.length === 0 && devices.length > 0 && <p className="table-empty">Aucun appareil ne correspond à « {filter} ».</p>}
    </div>
  );
}
