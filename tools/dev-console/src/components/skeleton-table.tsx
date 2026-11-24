'use client';

import React from "react";

export const TableRowSkeleton: React.FC<{ rows?: number; cols?: number }> = ({
  rows = 5,
  cols = 4,
}) => {
  return (
    <>
      {Array.from({ length: rows }).map((_, rIdx) => (
        <tr key={rIdx} className="border-t animate-pulse">
          {Array.from({ length: cols }).map((_, cIdx) => (
            <td key={cIdx} className="px-6 py-4">
              <div className="h-4 w-full bg-muted rounded" />
            </td>
          ))}
        </tr>
      ))}
    </>
  );
};

export const SkeletonTable: React.FC<{ rows?: number; cols?: number }> = ({
  rows = 5,
  cols = 4,
}) => {
  return (
    <div className="w-full animate-pulse">
      <div className="rounded-md border overflow-hidden">
        <table className="min-w-full divide-y divide-border">
          <thead className="bg-muted/50">
            <tr>
              {Array.from({ length: cols }).map((_, i) => (
                <th key={i} className="px-6 py-3">
                  <div className="h-4 w-24 bg-muted rounded" />
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            <TableRowSkeleton rows={rows} cols={cols} />
          </tbody>
        </table>
      </div>
    </div>
  );
};

export default SkeletonTable;
