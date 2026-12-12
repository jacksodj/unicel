import { useId } from 'react';
import type { MetricSystem, UnitGroup, UnitPreferences, UnitSystem } from '../api/dtos';

// The tab panels of the unit preferences dialog. They show the preferences
// they are given and report each change through `update`; the dialog
// (`UnitPreferencesDialog`, with `useUnitPreferencesForm`) owns the state.

/**
 * A dropdown of the units of one dimension, as the backend lists them
 * (`list_units`). With a system, units of the other system are left out.
 * The current value is always offered, so the dropdown never shows a
 * different unit than the one set.
 */
export function UnitSelect({
  label,
  groups,
  dimension,
  system,
  value,
  onChange,
  description,
  className = 'w-full',
}: {
  label: string;
  description?: string;
  groups: UnitGroup[];
  dimension: string;
  system?: UnitSystem;
  value: string;
  onChange: (value: string) => void;
  className?: string;
}) {
  const id = useId();
  const units = (groups.find((g) => g.dimension === dimension)?.units ?? []).filter(
    (unit) => !system || unit.system === null || unit.system === system
  );
  const options = units.some((unit) => unit.symbol === value)
    ? units
    : [{ symbol: value, label: value, system: null }, ...units];
  return (
    <div>
      <label htmlFor={id} className="block text-sm font-medium text-gray-700 mb-2">
        {label}
      </label>
      {description && <p className="text-sm text-gray-600 mb-4">{description}</p>}
      <select
        id={id}
        className={`${className} px-3 py-2 border border-gray-300 rounded focus:outline-none focus:ring-2 focus:ring-blue-500`}
        value={value}
        onChange={(e) => onChange(e.target.value)}
      >
        {options.map((unit) => (
          <option key={unit.symbol} value={unit.symbol}>
            {unit.label}
          </option>
        ))}
      </select>
    </div>
  );
}

interface PanelProps {
  preferences: UnitPreferences;
  /** The unit library's units by dimension (`list_units`). */
  unitGroups: UnitGroup[];
  /** Change some preferences (not saved until the dialog saves). */
  update: (changes: Partial<UnitPreferences>) => void;
}

/** Metric: CGS or MKS, and the metric units of each dimension. */
export function MetricPanel({
  preferences,
  unitGroups,
  update,
  chooseMetricSystem,
}: PanelProps & { chooseMetricSystem: (system: MetricSystem) => void }) {
  return (
    <div className="space-y-6">
      {/* Metric System Choice */}
      <div>
        <label className="block text-sm font-semibold text-gray-700 mb-2">Metric System</label>
        <div className="space-y-2">
          <label className="flex items-center gap-3 p-3 border border-gray-300 rounded hover:bg-gray-50 cursor-pointer">
            <input
              type="radio"
              name="metricSystem"
              checked={preferences.metric_system === 'MKS'}
              onChange={() => chooseMetricSystem('MKS')}
              className="w-4 h-4"
            />
            <div>
              <div className="font-medium">MKS (Meter-Kilogram-Second)</div>
              <div className="text-sm text-gray-600">
                Standard SI units: meters, kilograms, seconds
              </div>
            </div>
          </label>
          <label className="flex items-center gap-3 p-3 border border-gray-300 rounded hover:bg-gray-50 cursor-pointer">
            <input
              type="radio"
              name="metricSystem"
              checked={preferences.metric_system === 'CGS'}
              onChange={() => chooseMetricSystem('CGS')}
              className="w-4 h-4"
            />
            <div>
              <div className="font-medium">CGS (Centimeter-Gram-Second)</div>
              <div className="text-sm text-gray-600">
                Alternative metric: centimeters, grams, seconds
              </div>
            </div>
          </label>
        </div>
      </div>

      {/* Metric Units */}
      <div className="grid grid-cols-2 gap-4">
        <UnitSelect
          label="Length Unit"
          groups={unitGroups}
          dimension="Length"
          system="metric"
          value={preferences.metric_length}
          onChange={(value) => update({ metric_length: value })}
        />

        <UnitSelect
          label="Mass Unit"
          groups={unitGroups}
          dimension="Mass"
          system="metric"
          value={preferences.metric_mass}
          onChange={(value) => update({ metric_mass: value })}
        />

        <UnitSelect
          label="Time Unit"
          groups={unitGroups}
          dimension="Time"
          system="metric"
          value={preferences.metric_time}
          onChange={(value) => update({ metric_time: value })}
        />

        <UnitSelect
          label="Temperature Unit"
          groups={unitGroups}
          dimension="Temperature"
          system="metric"
          value={preferences.metric_temperature}
          onChange={(value) => update({ metric_temperature: value })}
        />
      </div>
    </div>
  );
}

/** Imperial: the imperial units of each dimension. */
export function ImperialPanel({ preferences, unitGroups, update }: PanelProps) {
  return (
    <div className="space-y-6">
      <div className="grid grid-cols-2 gap-4">
        <UnitSelect
          label="Length Unit"
          groups={unitGroups}
          dimension="Length"
          system="imperial"
          value={preferences.imperial_length}
          onChange={(value) => update({ imperial_length: value })}
        />

        <UnitSelect
          label="Mass Unit"
          groups={unitGroups}
          dimension="Mass"
          system="imperial"
          value={preferences.imperial_mass}
          onChange={(value) => update({ imperial_mass: value })}
        />

        <UnitSelect
          label="Time Unit"
          groups={unitGroups}
          dimension="Time"
          system="imperial"
          value={preferences.imperial_time}
          onChange={(value) => update({ imperial_time: value })}
        />

        <UnitSelect
          label="Temperature Unit"
          groups={unitGroups}
          dimension="Temperature"
          system="imperial"
          value={preferences.imperial_temperature}
          onChange={(value) => update({ imperial_temperature: value })}
        />
      </div>
    </div>
  );
}

/** Digital storage: the default unit for bytes and tokens. */
export function DigitalStoragePanel({ preferences, unitGroups, update }: PanelProps) {
  return (
    <div className="space-y-6">
      <UnitSelect
        label="Default Digital Storage Unit"
        description="Choose the default unit for displaying digital storage and token values"
        className="w-full max-w-md"
        groups={unitGroups}
        dimension="DigitalStorage"
        value={preferences.digital_storage_unit}
        onChange={(value) => update({ digital_storage_unit: value })}
      />

      <div className="bg-blue-50 border border-blue-200 rounded p-4">
        <div className="flex gap-2">
          <span className="text-blue-600">ℹ️</span>
          <div className="text-sm text-blue-900">
            <p className="font-medium mb-1">Note:</p>
            <p>
              This setting applies to all digital storage and token units (Tok, MTok, etc.) when no
              specific unit is entered.
            </p>
          </div>
        </div>
      </div>
    </div>
  );
}

/** Time rates: the time unit rate denominators are shown in. */
export function TimeRatesPanel({ preferences, unitGroups, update }: PanelProps) {
  return (
    <div className="space-y-6">
      <UnitSelect
        label="Time Unit for Rates"
        description="When displaying rate units (e.g., $/hr, mi/hr), convert the time denominator to this unit"
        className="w-full max-w-md"
        groups={unitGroups}
        dimension="Time"
        value={preferences.time_rate_unit}
        onChange={(value) => update({ time_rate_unit: value })}
      />

      <div className="bg-blue-50 border border-blue-200 rounded p-4">
        <div className="flex gap-2">
          <span className="text-blue-600">ℹ️</span>
          <div className="text-sm text-blue-900">
            <p className="font-medium mb-1">Example:</p>
            <p>
              If you enter "100 $/hr" and set this to "month", the cell will display as "$/month" in
              Metric or Imperial mode with the value automatically converted to the monthly rate.
            </p>
          </div>
        </div>
      </div>
    </div>
  );
}

/** Currency: the preferred currency and the exchange rates. */
export function CurrencyPanel({ preferences, update }: Omit<PanelProps, 'unitGroups'>) {
  return (
    <div className="space-y-6">
      <div>
        <label className="block text-sm font-medium text-gray-700 mb-2">Preferred Currency</label>
        <select
          className="w-full max-w-md px-3 py-2 border border-gray-300 rounded focus:outline-none focus:ring-2 focus:ring-blue-500"
          value={preferences.currency}
          onChange={(e) => update({ currency: e.target.value })}
        >
          {Object.keys(preferences.currency_rates).map((curr) => (
            <option key={curr} value={curr}>
              {curr}
            </option>
          ))}
        </select>
      </div>

      <div>
        <label className="block text-sm font-semibold text-gray-700 mb-3">
          Currency Exchange Rates (relative to USD)
        </label>
        <div className="space-y-3 max-w-2xl">
          {Object.entries(preferences.currency_rates)
            .sort(([a], [b]) => a.localeCompare(b))
            .map(([currency, rate]) => (
              <div key={currency} className="flex items-center gap-4">
                <div className="w-20 font-medium text-gray-700">{currency}</div>
                <div className="flex-1 flex items-center gap-2">
                  <span className="text-gray-600">=</span>
                  <input
                    type="number"
                    step="0.01"
                    className="flex-1 px-3 py-2 border border-gray-300 rounded focus:outline-none focus:ring-2 focus:ring-blue-500"
                    value={rate}
                    onChange={(e) => {
                      const newRate = parseFloat(e.target.value);
                      if (!isNaN(newRate)) {
                        update({
                          currency_rates: {
                            ...preferences.currency_rates,
                            [currency]: newRate,
                          },
                        });
                      }
                    }}
                    disabled={currency === 'USD'}
                  />
                  <span className="text-gray-600 w-12">USD</span>
                </div>
              </div>
            ))}
        </div>
      </div>

      <div className="bg-yellow-50 border border-yellow-200 rounded p-4">
        <div className="flex gap-2">
          <span className="text-yellow-600">⚠️</span>
          <div className="text-sm text-yellow-900">
            <p className="font-medium mb-1">Important:</p>
            <p>
              Exchange rates should be updated regularly for accurate conversions. Rates are
              relative to 1 USD.
            </p>
          </div>
        </div>
      </div>
    </div>
  );
}
