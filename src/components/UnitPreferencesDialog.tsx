import { useId, useState } from 'react';
import { useUnitPreferencesForm } from '../hooks/useUnitPreferencesForm';
import {
  CurrencyPanel,
  DigitalStoragePanel,
  ImperialPanel,
  MetricPanel,
  TimeRatesPanel,
} from './UnitPreferencesPanels';

interface UnitPreferencesDialogProps {
  isOpen: boolean;
  onClose: () => void;
  onSave?: () => void;
  /** The sheet shown, whose units in use are listed. */
  sheetIndex?: number;
}

/**
 * The unit preferences dialog: one tab per group of preferences, the units
 * in use on the sheet shown, and Save or Cancel. Its state is
 * `useUnitPreferencesForm`'s; the tabs are in `UnitPreferencesPanels`.
 */
export default function UnitPreferencesDialog({
  isOpen,
  onClose,
  onSave,
  sheetIndex = 0,
}: UnitPreferencesDialogProps) {
  const form = useUnitPreferencesForm({ isOpen, sheetIndex, onClose, onSave });
  const { preferences, unitGroups, unitsInUse, loading, saving, update } = form;
  const [activeTab, setActiveTab] = useState<
    'metric' | 'imperial' | 'digital' | 'rates' | 'currency'
  >('metric');
  const titleId = useId();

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
            <MetricPanel
              preferences={preferences}
              unitGroups={unitGroups}
              update={update}
              chooseMetricSystem={form.chooseMetricSystem}
            />
          )}
          {activeTab === 'imperial' && (
            <ImperialPanel preferences={preferences} unitGroups={unitGroups} update={update} />
          )}
          {activeTab === 'digital' && (
            <DigitalStoragePanel
              preferences={preferences}
              unitGroups={unitGroups}
              update={update}
            />
          )}
          {activeTab === 'rates' && (
            <TimeRatesPanel preferences={preferences} unitGroups={unitGroups} update={update} />
          )}
          {activeTab === 'currency' && <CurrencyPanel preferences={preferences} update={update} />}
        </div>

        {/* Footer */}
        <div className="border-t border-gray-200 px-6 py-4 flex justify-end gap-3">
          <button
            className="px-4 py-2 text-gray-700 hover:bg-gray-100 rounded"
            onClick={form.cancel}
            disabled={saving}
          >
            Cancel
          </button>
          <button
            className="px-4 py-2 bg-blue-600 text-white rounded hover:bg-blue-700 disabled:bg-gray-400"
            onClick={form.save}
            disabled={saving}
          >
            {saving ? 'Saving...' : 'Save Changes'}
          </button>
        </div>
      </div>
    </div>
  );
}
