import React, { useId } from 'react';

interface ResponsiveTableProps {
  caption: string;
  headers: React.ReactNode[];
  children: React.ReactNode;
  maxHeight?: string;
}

/**
 * Accessible responsive table following modern-web-guidance `responsive-table`:
 * - Keyboard-scrollable `tabIndex={0}` region with `role="region"` and `aria-labelledby`
 * - `container-type: inline-size` wrapper shifting to stacked blocks below 640px
 * - Sticky `<thead>` on desktop and CSS custom-property `::before` labels when stacked
 */
export function ResponsiveTable({
  caption,
  headers,
  children,
  maxHeight,
}: ResponsiveTableProps) {
  const captionId = useId();
  return (
    <div
      tabIndex={0}
      role="region"
      aria-labelledby={captionId}
      className="table-wrapper"
      style={maxHeight ? { maxBlockSize: maxHeight } : undefined}
    >
      <table>
        <caption id={captionId} className="visually-hidden">
          {caption}
        </caption>
        <thead>
          <tr>
            {headers.map((h, i) => (
              <th key={i} scope="col">
                {h}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>{children}</tbody>
      </table>
    </div>
  );
}

interface DataCellProps extends React.TdHTMLAttributes<HTMLTableCellElement> {
  label: string;
  children: React.ReactNode;
}

/** Data cell that exposes its column header as `--cell-label` for `@container (width < 640px)`. */
export function DataCell({ label, style, children, ...rest }: DataCellProps) {
  const escaped = label.replace(/\\/g, '\\\\').replace(/"/g, '\\"');
  return (
    <td
      style={{ ...style, '--cell-label': `"${escaped}"` } as React.CSSProperties}
      {...rest}
    >
      {children}
    </td>
  );
}
