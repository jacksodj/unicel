/**
 * The unit preferences in the mobile viewer: the desktop dialog's state
 * (`useUnitPreferencesForm`: the workbook's preferences, the backend's unit
 * list and the units in use) and its panels (`UnitPreferencesPanels`), in a
 * touch-sized sheet with the panels as a scrolling row of tabs.
 *
 * Apply sends the preferences to the open workbook, which recalculates
 * (currency rates reach formulas, D57) and redisplays. The viewer cannot
 * save files, so they last until the workbook is closed; the sheet says so.
 */

import { useState } from 'react';
import { useUnitPreferencesForm } from '../../hooks/useUnitPreferencesForm';
import {
  CurrencyPanel,
  DigitalStoragePanel,
  ImperialPanel,
  MetricPanel,
  TimeRatesPanel,
} from '../UnitPreferencesPanels';
import { MobileSheet, TOUCH_TARGET } from './MobileSheet';

/** The one line that says the preferences are not written back to the file. */
export const NOT_SAVED_NOTE =
  'Changes apply to this workbook until you close it. The viewer cannot save them to the file.';

const TABS = [
  { id: 'metric', label: 'Metric' },
  { id: 'imperial', label: 'Imperial' },
  { id: 'digital', label: 'Digital Storage' },
  { id: 'rates', label: 'Time Rates' },
  { id: 'currency', label: 'Currency' },
] as const;

type TabId = (typeof TABS)[number]['id'];

interface MobileUnitPreferencesSheetProps {
  /** The sheet shown, whose units in use are listed. */
  sheetIndex: number;
  fullScreen: boolean;
  onClose: () => void;
  /** The preferences were applied; redisplay the cells. */
  onApplied: () => void;
}

export function MobileUnitPreferencesSheet({
  sheetIndex,
  fullScreen,
  onClose,
  onApplied,
}: MobileUnitPreferencesSheetProps) {
  const form = useUnitPreferencesForm({ isOpen: true, sheetIndex, onClose, onSave: onApplied });
  const { preferences, unitGroups, unitsInUse, loading, saving, update } = form;
  const [tab, setTab] = useState<TabId>('metric');
  const ready = !loading && preferences !== null;

  return (
    <MobileSheet
      title="Unit Preferences"
      fullScreen={fullScreen}
      onDismiss={form.cancel}
      busy={!ready}
      leading={{ label: 'Cancel', onClick: form.cancel, disabled: saving }}
      trailing={{
        label: saving ? 'Applying…' : 'Apply',
        onClick: form.save,
        disabled: !ready || saving,
      }}
    >
      <p className="px-4 py-2 text-xs text-gray-600 bg-gray-50 border-b border-gray-200">
        {NOT_SAVED_NOTE}
      </p>

      {!ready || !preferences ? (
        <p className="p-6 text-center text-gray-600">Loading preferences...</p>
      ) : (
        <>
          <div
            role="tablist"
            aria-label="Preference groups"
            className="flex gap-1 overflow-x-auto px-2 border-b border-gray-200"
          >
            {TABS.map(({ id, label }) => (
              <button
                key={id}
                type="button"
                role="tab"
                aria-selected={tab === id}
                onClick={() => setTab(id)}
                className={`shrink-0 px-3 text-sm font-medium whitespace-nowrap ${
                  tab === id ? 'border-b-2 border-blue-600 text-blue-600' : 'text-gray-600'
                }`}
                style={TOUCH_TARGET}
              >
                {label}
              </button>
            ))}
          </div>

          <div className="touch-form p-4">
            {unitsInUse.length > 0 && (
              <p className="mb-4 text-xs text-gray-600">
                Base units on this sheet: {unitsInUse.join(', ')}
              </p>
            )}
            {tab === 'metric' && (
              <MetricPanel
                preferences={preferences}
                unitGroups={unitGroups}
                update={update}
                chooseMetricSystem={form.chooseMetricSystem}
              />
            )}
            {tab === 'imperial' && (
              <ImperialPanel preferences={preferences} unitGroups={unitGroups} update={update} />
            )}
            {tab === 'digital' && (
              <DigitalStoragePanel
                preferences={preferences}
                unitGroups={unitGroups}
                update={update}
              />
            )}
            {tab === 'rates' && (
              <TimeRatesPanel preferences={preferences} unitGroups={unitGroups} update={update} />
            )}
            {tab === 'currency' && <CurrencyPanel preferences={preferences} update={update} />}
          </div>
        </>
      )}
    </MobileSheet>
  );
}
