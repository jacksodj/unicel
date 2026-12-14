/**
 * Platform detection hook for iOS/mobile devices
 *
 * Enhanced to detect:
 * - Device type (iPhone vs iPad vs Desktop)
 * - Screen size and orientation
 * - Tauri iOS context
 * - Touch capability
 *
 * Usage:
 * const {
 *   isMobile,
 *   isTablet,
 *   isTouchDevice,
 *   isIOS,
 *   isTauriIOS,
 *   screenSize,
 *   orientation,
 *   isLandscape,
 *   isPortrait
 * } = useMobile();
 */

import { useEffect, useState } from 'react';

export type ScreenSize = 'small' | 'medium' | 'large';
export type Orientation = 'portrait' | 'landscape';

export interface MobilePlatform {
  isMobile: boolean;
  isTablet: boolean;
  isTouchDevice: boolean;
  isIOS: boolean;
  isTauriIOS: boolean;
  screenSize: ScreenSize;
  orientation: Orientation;
  isLandscape: boolean;
  isPortrait: boolean;
  screenWidth: number;
  screenHeight: number;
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

function currentPlatform(): MobilePlatform {
  const { isPhone, isTabletDevice } = detectAppleDevice(
    navigator.userAgent,
    navigator.maxTouchPoints ?? 0
  );
  // Detect if running in Tauri (window.__TAURI__ or window.__TAURI_INTERNALS__)
  const isTauri = '__TAURI__' in window || '__TAURI_INTERNALS__' in window;

  const width = window.innerWidth;
  const height = window.innerHeight;
  // Small: iPhone SE, mini (< 400px); medium: other iPhones; large: iPad (>= 700px)
  const screenSize: ScreenSize = width < 400 ? 'small' : width < 700 ? 'medium' : 'large';
  const orientation: Orientation = width > height ? 'landscape' : 'portrait';
  const isIOS = isPhone || isTabletDevice;

  return {
    isMobile: isPhone,
    isTablet: isTabletDevice,
    isTouchDevice: isIOS,
    isIOS,
    isTauriIOS: isTauri && isIOS,
    screenSize,
    orientation,
    isLandscape: orientation === 'landscape',
    isPortrait: orientation === 'portrait',
    screenWidth: width,
    screenHeight: height,
  };
}

export function useMobile(): MobilePlatform {
  // Computed on the first render, so an iPhone or iPad never mounts the
  // desktop UI first.
  const [platform, setPlatform] = useState<MobilePlatform>(currentPlatform);

  useEffect(() => {
    const update = () => setPlatform(currentPlatform());

    // Re-check on window resize and orientation change
    window.addEventListener('resize', update);
    window.addEventListener('orientationchange', update);

    return () => {
      window.removeEventListener('resize', update);
      window.removeEventListener('orientationchange', update);
    };
  }, []);

  return platform;
}
