'use client';

import * as React from "react";
import { DropdownMenu, DropdownMenuContent, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { Input } from "@/components/ui/input";
import { ScrollArea } from "@/components/ui/scroll-area";
import { EmptyState } from "@/components/empty";
import { MagnifyingGlassPlusIcon } from "@heroicons/react/24/solid";

export interface ISelectCustomOption {
  id: string;
  name: string | null;
}

export interface ISelectCustom {
  options: ISelectCustomOption[];
  placeholder?: string;
  optionValue?: string | null;
  setOptionValue: (val: string | null) => void;
  className?: string;
}

export const SelectCustom: React.FC<ISelectCustom> = ({
  options,
  placeholder = "Chọn giá trị",
  optionValue,
  setOptionValue,
  className
}) => {
  const [open, setOpen] = React.useState(false);
  const [query, setQuery] = React.useState("");
  const [valSearch, setValSearch] = React.useState("");

  const onChangeSearch = (e: React.ChangeEvent<HTMLInputElement>) => {
    setQuery(e.target.value);
  };

  const optionFilters = React.useMemo(() => {
    return options?.filter((item) => item?.name?.trim()?.toUpperCase()?.includes(valSearch?.trim()?.toUpperCase()));
  }, [options, valSearch]);

  React.useEffect(() => {
    if (!query) return setValSearch("");
    const handler = setTimeout(() => {
      setValSearch(query);
    }, 300);
    return () => clearTimeout(handler);
  }, [query]);

  return (
    <DropdownMenu open={open} onOpenChange={setOpen}>
      <DropdownMenuTrigger className="w-full text-left">
        <div className={`text-secondary-foreground font-medium text-sm w-full h-9 px-3 py-2 justify-between inline-flex items-center cursor-pointer gap-2 rounded-md border border-input bg-background shadow-xs hover:bg-accent hover:text-accent-foreground ${className || ''}`}>
          <p className="truncate">{optionValue ? options?.find((i) => i.id === optionValue)?.name : placeholder}</p>
          <MagnifyingGlassPlusIcon className="h-4 w-4 shrink-0 text-muted-foreground" />
        </div>
      </DropdownMenuTrigger>
      <DropdownMenuContent className="p-2 w-72">
        <Input value={query} onChange={onChangeSearch} placeholder="Tìm kiếm nhanh..." className="h-8 text-xs mb-2" />
        <ScrollArea className="h-48">
          {optionFilters?.map((dt) => (
            <div
              className="relative flex cursor-pointer select-none items-center gap-2 rounded-sm px-2 py-1.5 text-sm outline-none transition-colors hover:bg-accent hover:text-accent-foreground"
              key={dt.id}
              onClick={() => {
                setOptionValue(dt?.id);
                setOpen(false);
              }}
            >
              {dt.name}
            </div>
          ))}
          {!optionFilters?.length ? <EmptyState title="Không tìm thấy" className="py-4" /> : null}
        </ScrollArea>
      </DropdownMenuContent>
    </DropdownMenu>
  );
};

export default SelectCustom;
