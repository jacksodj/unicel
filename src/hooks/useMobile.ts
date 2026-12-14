/**
 * Which device the app runs on: a phone, a tablet or a desktop, and the
 * window's orientation.
 *
 * The native layer is the source of truth. The Tauri shell runs a script
 * in the page before any of the app's own (`app_builder::platform_script`
 * in src-tauri) that sets `window.__UNICEL_PLATFORM__` to `"ios"`,
 * `"android"` or `"desktop"`, so the first render already knows: an iPad,
 * whose web view reports itself as a Mac, never flashes the desktop UI,
 * and a Mac is never taken for an iPad. Within iOS the user agent tells an
 * iPhone (it says so) from an iPad (it says iPad or Mac). Without the
 * native value (the frontend in a plain browser, `npm run dev`) the user
 * agent and touch points decide, as a best guess.
 */

import { useEffect, useState } from 'react';

declare global {
  interface Window {
    /** Set by the Tauri shell before the app loads (see above). */
    __UNICEL_PLATFORM__?: unknown;
  }
}

/** What the shell says it is (`Platform::WEBVIEW_PLATFORM` in src-tauri). */
export type NativePlatform = 'ios' | 'android' | 'desktop';

/** The UI to show: the mobile viewer on a phone or tablet, else the desktop UI. */
export type DeviceKind = 'phone' | 'tablet' | 'desktop';

export type Orientation = 'portrait' | 'landscape';

export interface MobilePlatform {
  device: DeviceKind;
  isPhone: boolean;
  isTablet: boolean;
  orientation: Orientation;
  isLandscape: boolean;
}

/** The platform the shell injected, or null when there is none (a plain browser). */
export function nativePlatform(value: unknown = window.__UNICEL_PLATFORM__): NativePlatform | null {
  return value === 'ios' || value === 'android' || value === 'desktop' ? value : null;
}

/** Whether the user agent is an iPhone/iPod, and whether it is an iPad. */
export function detectAppleDevice(
  userAgent: string,
  maxTouchPoints: number
): { isPhone: boolean; isTabletDevice: boolean } {
  const isPhone = /iPhone|iPod/.test(userAgent);
  // iPadOS 13+ reports itself as a Mac; a Mac with a touch screen is an iPad.
  const isTabletDevice =
    /iPad/.test(userAgent) || (/Macintosh/.test(userAgent) && maxTouchPoints > 1);
  return { isPhone, isTabletDevice };
}

/** The device, from the shell's platform when there is one (see the module comment). */
export function detectDevice(
  native: NativePlatform | null,
  userAgent: string,
  maxTouchPoints: number
): DeviceKind {
  switch (native) {
    case 'desktop':
      return 'desktop';
    case 'ios':
      return /iPhone|iPod/.test(userAgent) ? 'phone' : 'tablet';
    case 'android':
      return /Mobile/.test(userAgent) ? 'phone' : 'tablet';
    case null: {
      const { isPhone, isTabletDevice } = detectAppleDevice(userAgent, maxTouchPoints);
      return isPhone ? 'phone' : isTabletDevice ? 'tablet' : 'desktop';
    }
  }
}

/** The device this page runs on (it does not change while the app runs). */
export function currentDevice(): DeviceKind {
  return detectDevice(nativePlatform(), navigator.userAgent, navigator.maxTouchPoints ?? 0);
}

function currentPlatform(): MobilePlatform {
  const device = currentDevice();
  const orientation: Orientation =
    window.innerWidth > window.innerHeight ? 'landscape' : 'portrait';
  return {
    device,
    isPhone: device === 'phone',
    isTablet: device === 'tablet',
    orientation,
    isLandscape: orientation === 'landscape',
  };
}

/** The device and the orientation, updated when the window turns or resizes. */
export function useMobile(): MobilePlatform {
  // Computed on the first render, so an iPhone or iPad never mounts the
  // desktop UI first.
  const [platform, setPlatform] = useState<MobilePlatform>(currentPlatform);

  useEffect(() => {
    const update = () => setPlatform(currentPlatform());
    window.addEventListener('resize', update);
    window.addEventListener('orientationchange', update);
    return () => {
      window.removeEventListener('resize', update);
      window.removeEventListener('orientationchange', update);
    };
  }, []);

  return platform;
}
