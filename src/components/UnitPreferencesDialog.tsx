import { useState, useEffect, useCallback, useId, useRef } from 'react';
import { tauriApi, UnitGroup, UnitPreferences } from '../api/tauri';
import { errorMessage } from '../api/errors';

interface UnitPreferencesDialogProps {
  isOpen: boolean;
  onClose: () => void;
  onSave?: () => void;
  /** The sheet shown, whose units in use are listed. */
  sheetIndex?: number;
}

type System = 'metric' | 'imperial';

/**
 * A dropdown of the units of one dimension, as the backend lists them
 * (`list_units`). With a system, units of the other system are left out.
 * The current value is always offered, so the dropdown never shows a
 * different unit than the one set.
 */
function UnitSelect({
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
  system?: System;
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

export default function UnitPreferencesDialog({
  isOpen,
  onClose,
  onSave,
  sheetIndex = 0,
}: UnitPreferencesDialogProps) {
  const [preferences, setPreferences] = useState<UnitPreferences | null>(null);
  const [unitGroups, setUnitGroups] = useState<UnitGroup[]>([]);
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [activeTab, setActiveTab] = useState<
    'metric' | 'imperial' | 'digital' | 'rates' | 'currency'
  >('metric');
  const [unitsInUse, setUnitsInUse] = useState<string[]>([]);
  // The preferences as the dialog found them. Choosing CGS or MKS changes
  // the backend at once (it owns the defaults that follow), so Cancel puts
  // these back if that happened.
  const openedWith = useRef<UnitPreferences | null>(null);
  const [metricSystemChanged, setMetricSystemChanged] = useState(false);
  const titleId = useId();

  const loadPreferences = useCallback(async () => {
    try {
      setLoading(true);
      setMetricSystemChanged(false);
      // Load preferences and units separately with individual error handling
      const prefs = await tauriApi.getUnitPreferences();
      openedWith.current = prefs;
      setPreferences(prefs);

      try {
        setUnitGroups(await tauriApi.listUnits());
      } catch (unitsError) {
        console.warn('Failed to load the unit list:', errorMessage(unitsError));
        setUnitGroups([]);
      }

      // Try to load base units in use, but don't fail if it errors
      try {
        const units = await tauriApi.getBaseUnitsInUse(sheetIndex);
        setUnitsInUse(units);
      } catch (unitsError) {
        console.warn('Failed to load base units in use:', errorMessage(unitsError));
        setUnitsInUse([]);
      }
    } catch (error) {
      console.error('Failed to load preferences:', errorMessage(error));
    } finally {
      setLoading(false);
    }
  }, [sheetIndex]);

  /** Choose CGS or MKS in the backend and take the length and mass units it sets. */
  const chooseMetricSystem = async (system: 'CGS' | 'MKS') => {
    try {
      await tauriApi.setMetricSystem(system);
      setMetricSystemChanged(true);
      const updated = await tauriApi.getUnitPreferences();
      setPreferences((current) =>
        current
          ? {
              ...current,
              metric_system: updated.metric_system,
              metric_length: updated.metric_length,
              metric_mass: updated.metric_mass,
            }
          : updated
      );
    } catch (error) {
      console.error(
        '[UnitPreferencesDialog] Failed to set the metric system:',
        errorMessage(error)
      );
    }
  };

  const handleCancel = async () => {
    if (metricSystemChanged && openedWith.current) {
      try {
        await tauriApi.updateUnitPreferences(openedWith.current);
      } catch (error) {
        console.error(
          '[UnitPreferencesDialog] Failed to restore preferences:',
          errorMessage(error)
        );
      }
    }
    onClose();
  };

  useEffect(() => {
    if (isOpen) {
      loadPreferences();
    }
  }, [isOpen, loadPreferences]);

  const handleSave = async () => {
    if (!preferences) {
      return;
    }

    try {
      setSaving(true);
      await tauriApi.updateUnitPreferences(preferences);
      onSave?.();
      onClose();
    } catch (error) {
      console.error('[UnitPreferencesDialog] Failed to save preferences:', errorMessage(error));
    } finally {
      setSaving(false);
    }
  };

  if (!isOpen) return null;

  if (loading || !preferences) {
    return (
      <div className="fixed inset-0 z-50 flex items-center justify-center bg-black bg-opacity-50">
        <div
          className="bg-white rounded-lg p-8"
          role="dialog"
          aria-modal="true"
          aria-label="Unit Preferences"
          aria-busy="true"
        >
          <div className="text-center">Loading preferences...</div>
        </div>
      </div>
    );
  }

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black bg-opacity-50">
      <div
        className="bg-white rounded-lg shadow-xl w-full max-w-4xl max-h-[90vh] overflow-hidden flex flex-col"
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
      >
        {/* Header */}
        <div className="bg-blue-600 text-white px-6 py-4">
          <h2 id={titleId} className="text-xl font-semibold">
            Unit Preferences
          </h2>
          <p className="text-sm text-blue-100 mt-1">
            Configure how units are displayed in Metric and Imperial modes
          </p>
        </div>

        {/* Tabs */}
        <div className="border-b border-gray-200 flex" role="tablist">
          {[
            { id: 'metric' as const, label: 'Metric System', icon: '🌍' },
            { id: 'imperial' as const, label: 'Imperial System', icon: '🇺🇸' },
            { id: 'digital' as const, label: 'Digital Storage', icon: '💾' },
            { id: 'rates' as const, label: 'Time Rates', icon: '⏱️' },
            { id: 'currency' as const, label: 'Currency', icon: '💰' },
          ].map((tab) => (
            <button
              key={tab.id}
              role="tab"
              aria-selected={activeTab === tab.id}
              className={`flex-1 px-6 py-3 text-sm font-medium flex items-center justify-center gap-2 ${
                activeTab === tab.id
                  ? 'border-b-2 border-blue-600 text-blue-600 bg-blue-50'
                  : 'text-gray-600 hover:bg-gray-50'
              }`}
              onClick={() => setActiveTab(tab.id)}
            >
              <span aria-hidden="true">{tab.icon}</span>
              <span>{tab.label}</span>
            </button>
          ))}
        </div>

        {/* Content */}
        <div className="flex-1 overflow-y-auto p-6">
          {/* Base Units in Use Section */}
          {unitsInUse.length > 0 && (
            <div className="mb-6 bg-gray-50 border border-gray-200 rounded-lg p-4">
              <h3 className="text-sm font-semibold text-gray-700 mb-1">Base Units in Use</h3>
              <p className="text-xs text-gray-500 mb-3">
                Simplified units (exponents and duplicates removed)
              </p>
              <div className="flex flex-wrap gap-2">
                {unitsInUse.map((unit) => (
                  <span
                    key={unit}
                    className="px-2 py-1 bg-white border border-gray-300 rounded text-sm text-gray-700"
                  >
                    {unit}
                  </span>
                ))}
              </div>
              <p className="text-xs text-gray-600 mt-2">
                These are the base units detected in your current sheet. Configure how they display
                in different modes below.
              </p>
            </div>
          )}

          {activeTab === 'metric' && (
            <div className="space-y-6">
              {/* Metric System Choice */}
              <div>
                <label className="block text-sm font-semibold text-gray-700 mb-2">
                  Metric System
                </label>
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
                  onChange={(value) => setPreferences({ ...preferences, metric_length: value })}
                />

                <UnitSelect
                  label="Mass Unit"
                  groups={unitGroups}
                  dimension="Mass"
                  system="metric"
                  value={preferences.metric_mass}
                  onChange={(value) => setPreferences({ ...preferences, metric_mass: value })}
                />

                <UnitSelect
                  label="Time Unit"
                  groups={unitGroups}
                  dimension="Time"
                  system="metric"
                  value={preferences.metric_time}
                  onChange={(value) => setPreferences({ ...preferences, metric_time: value })}
                />

                <UnitSelect
                  label="Temperature Unit"
                  groups={unitGroups}
                  dimension="Temperature"
                  system="metric"
                  value={preferences.metric_temperature}
                  onChange={(value) =>
                    setPreferences({ ...preferences, metric_temperature: value })
                  }
                />
              </div>
            </div>
          )}

          {activeTab === 'imperial' && (
            <div className="space-y-6">
              <div className="grid grid-cols-2 gap-4">
                <UnitSelect
                  label="Length Unit"
                  groups={unitGroups}
                  dimension="Length"
                  system="imperial"
                  value={preferences.imperial_length}
                  onChange={(value) => setPreferences({ ...preferences, imperial_length: value })}
                />

                <UnitSelect
                  label="Mass Unit"
                  groups={unitGroups}
                  dimension="Mass"
                  system="imperial"
                  value={preferences.imperial_mass}
                  onChange={(value) => setPreferences({ ...preferences, imperial_mass: value })}
                />

                <UnitSelect
                  label="Time Unit"
                  groups={unitGroups}
                  dimension="Time"
                  system="imperial"
                  value={preferences.imperial_time}
                  onChange={(value) => setPreferences({ ...preferences, imperial_time: value })}
                />

                <UnitSelect
                  label="Temperature Unit"
                  groups={unitGroups}
                  dimension="Temperature"
                  system="imperial"
                  value={preferences.imperial_temperature}
                  onChange={(value) =>
                    setPreferences({ ...preferences, imperial_temperature: value })
                  }
                />
              </div>
            </div>
          )}

          {activeTab === 'digital' && (
            <div className="space-y-6">
              <UnitSelect
                label="Default Digital Storage Unit"
                description="Choose the default unit for displaying digital storage and token values"
                className="w-full max-w-md"
                groups={unitGroups}
                dimension="DigitalStorage"
                value={preferences.digital_storage_unit}
                onChange={(value) =>
                  setPreferences({ ...preferences, digital_storage_unit: value })
                }
              />

              <div className="bg-blue-50 border border-blue-200 rounded p-4">
                <div className="flex gap-2">
                  <span className="text-blue-600">ℹ️</span>
                  <div className="text-sm text-blue-900">
                    <p className="font-medium mb-1">Note:</p>
                    <p>
                      This setting applies to all digital storage and token units (Tok, MTok, etc.)
                      when no specific unit is entered.
                    </p>
                  </div>
                </div>
              </div>
            </div>
          )}

          {activeTab === 'rates' && (
            <div className="space-y-6">
              <UnitSelect
                label="Time Unit for Rates"
                description="When displaying rate units (e.g., $/hr, mi/hr), convert the time denominator to this unit"
                className="w-full max-w-md"
                groups={unitGroups}
                dimension="Time"
                value={preferences.time_rate_unit}
                onChange={(value) => setPreferences({ ...preferences, time_rate_unit: value })}
              />

              <div className="bg-blue-50 border border-blue-200 rounded p-4">
                <div className="flex gap-2">
                  <span className="text-blue-600">ℹ️</span>
                  <div className="text-sm text-blue-900">
                    <p className="font-medium mb-1">Example:</p>
                    <p>
                      If you enter "100 $/hr" and set this to "month", the cell will display as
                      "$/month" in Metric or Imperial mode with the value automatically converted to
                      the monthly rate.
                    </p>
                  </div>
                </div>
              </div>
            </div>
          )}

          {activeTab === 'currency' && (
            <div className="space-y-6">
              <div>
                <label className="block text-sm font-medium text-gray-700 mb-2">
                  Preferred Currency
                </label>
                <select
                  className="w-full max-w-md px-3 py-2 border border-gray-300 rounded focus:outline-none focus:ring-2 focus:ring-blue-500"
                  value={preferences.currency}
                  onChange={(e) => setPreferences({ ...preferences, currency: e.target.value })}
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
                                setPreferences({
                                  ...preferences,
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
          )}
        </div>

        {/* Footer */}
        <div className="border-t border-gray-200 px-6 py-4 flex justify-end gap-3">
          <button
            className="px-4 py-2 text-gray-700 hover:bg-gray-100 rounded"
            onClick={handleCancel}
            disabled={saving}
          >
            Cancel
          </button>
          <button
            className="px-4 py-2 bg-blue-600 text-white rounded hover:bg-blue-700 disabled:bg-gray-400"
            onClick={handleSave}
            disabled={saving}
          >
            {saving ? 'Saving...' : 'Save Changes'}
          </button>
        </div>
      </div>
    </div>
  );
}
