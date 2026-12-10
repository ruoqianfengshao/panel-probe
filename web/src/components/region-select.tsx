import { Select } from './ui/input';
import type { SelectOption } from './ui/input';
import { REGIONS, normalizeRegionCode, regionFlag, regionLabel } from '../lib/regions';
import { useI18n } from '../lib/i18n';

export function RegionSelect({
  value,
  onChange,
  label,
  required = false,
}: {
  value: string;
  onChange: (code: string, flag: string) => void;
  label?: string;
  required?: boolean;
}) {
  const { t } = useI18n();
  const resolvedLabel = label ?? t('地区');
  const current = normalizeRegionCode(value);
  const options: SelectOption[] = REGIONS.map((region) => ({
    value: region.code,
    label: `${region.flag} ${region.name} (${region.code})`,
  }));

  if (current && !options.some((option) => option.value === current)) {
    options.unshift({ value: current, label: regionLabel(current) });
  }
  if (!current) {
    options.unshift({ value: '', label: t('-- 选择国家 / 地区 --'), disabled: true });
  }

  return (
    <Select
      label={resolvedLabel}
      value={current}
      onChange={(e) => {
        const code = e.target.value;
        onChange(code, regionFlag(code));
      }}
      options={options}
      placeholder={t('搜索国家 / 地区')}
      searchable
      required={required}
    />
  );
}
