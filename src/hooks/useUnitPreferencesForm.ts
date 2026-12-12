import { useCallback, useEffect, useRef, useState } from 'react';
import { tauriApi } from '../api/tauri';
import type { MetricSystem, UnitGroup, UnitPreferences } from '../api/dtos';
import { errorMessage } from '../api/errors';

export interface UnitPreferencesFormOptions {
  isOpen: boolean;
  /** The sheet shown, whose units in use are listed. */
  sheetIndex: number;
  onClose: () => void;
  onSave?: () => void;
}

export interface UnitPreferencesForm {
  /** The preferences being edited; null until loaded. */
  preferences: UnitPreferences | null;
  /** Change some preferences (kept here until saved). */
  update: (changes: Partial<UnitPreferences>) => void;
  unitGroups: UnitGroup[];
  unitsInUse: string[];
  loading: boolean;
  saving: boolean;
  /** Choose CGS or MKS in the backend and take the length and mass units it sets. */
  chooseMetricSystem: (system: MetricSystem) => Promise<void>;
  /** Close; if CGS or MKS was chosen, first put back what the dialog opened with. */
  cancel: () => Promise<void>;
  /** Save the preferences, report it, and close. */
  save: () => Promise<void>;
}

/**
 * The state of the unit preferences dialog: loads the preferences, the
 * unit lists and the units in use each time it opens, keeps the edits, and
 * saves or cancels them. Choosing CGS or MKS changes the backend at once
 * (it owns the units that follow), so Cancel restores what the dialog
 * opened with when that happened.
 */
export function useUnitPreferencesForm({
  isOpen,
  sheetIndex,
  onClose,
  onSave,
}: UnitPreferencesFormOptions): UnitPreferencesForm {
  const [preferences, setPreferences] = useState<UnitPreferences | null>(null);
  const [unitGroups, setUnitGroups] = useState<UnitGroup[]>([]);
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [unitsInUse, setUnitsInUse] = useState<string[]>([]);
  // The preferences as the dialog found them (see above).
  const openedWith = useRef<UnitPreferences | null>(null);
  const [metricSystemChanged, setMetricSystemChanged] = useState(false);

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

  const chooseMetricSystem = async (system: MetricSystem) => {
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

  const cancel = async () => {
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

  const save = async () => {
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

  const update = (changes: Partial<UnitPreferences>) => {
    if (preferences) setPreferences({ ...preferences, ...changes });
  };

  return {
    preferences,
    update,
    unitGroups,
    unitsInUse,
    loading,
    saving,
    chooseMetricSystem,
    cancel,
    save,
  };
}
