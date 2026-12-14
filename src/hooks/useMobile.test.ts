import { describe, expect, it } from 'vitest';
import { detectAppleDevice, detectDevice, nativePlatform } from './useMobile';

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

describe('detectDevice', () => {
  it('trusts the shell: an iPhone, and an iPad that reports a Mac', () => {
    expect(detectDevice('ios', IPHONE, 5)).toBe('phone');
    expect(detectDevice('ios', MAC, 5)).toBe('tablet');
    // Even if a web view reported no touch points, iOS is never the desktop.
    expect(detectDevice('ios', MAC, 0)).toBe('tablet');
    expect(detectDevice('ios', IPAD_LEGACY, 5)).toBe('tablet');
  });

  it('keeps the desktop on the desktop UI whatever the user agent says', () => {
    expect(detectDevice('desktop', MAC, 0)).toBe('desktop');
    expect(detectDevice('desktop', MAC, 5)).toBe('desktop');
    expect(detectDevice('desktop', WINDOWS, 10)).toBe('desktop');
  });

  it('falls back to the user agent without the shell (a plain browser)', () => {
    expect(detectDevice(null, IPHONE, 5)).toBe('phone');
    expect(detectDevice(null, MAC, 5)).toBe('tablet');
    expect(detectDevice(null, MAC, 0)).toBe('desktop');
  });

  it('reads only the names the shell sends', () => {
    expect(nativePlatform('ios')).toBe('ios');
    expect(nativePlatform('desktop')).toBe('desktop');
    expect(nativePlatform('android')).toBe('android');
    expect(nativePlatform(undefined)).toBeNull();
    expect(nativePlatform('macos')).toBeNull();
  });
});
