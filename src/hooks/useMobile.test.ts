import { describe, expect, it } from 'vitest';
import { detectAppleDevice } from './useMobile';

const IPHONE =
  'Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko)';
const IPAD_LEGACY = 'Mozilla/5.0 (iPad; CPU OS 12_0 like Mac OS X) AppleWebKit/605.1.15';
const MAC =
  'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)';
const WINDOWS = 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Edg/120.0';

describe('detectAppleDevice', () => {
  it('recognises iPhones and iPads, including iPadOS reporting a Mac', () => {
    expect(detectAppleDevice(IPHONE, 5)).toEqual({ isPhone: true, isTabletDevice: false });
    expect(detectAppleDevice(IPAD_LEGACY, 5)).toEqual({ isPhone: false, isTabletDevice: true });
    expect(detectAppleDevice(MAC, 5)).toEqual({ isPhone: false, isTabletDevice: true });
  });

  it('leaves desktops (the Mac, a Windows touch screen) on the desktop UI', () => {
    expect(detectAppleDevice(MAC, 0)).toEqual({ isPhone: false, isTabletDevice: false });
    expect(detectAppleDevice(WINDOWS, 10)).toEqual({ isPhone: false, isTabletDevice: false });
  });
});
