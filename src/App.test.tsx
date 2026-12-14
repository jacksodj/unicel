import { afterEach, describe, expect, it, vi } from 'vitest';
import { render, screen } from '@testing-library/react';
import App from './App';
import { FakeBackend } from './test/mobileBackend';

const invoke = vi.hoisted(() => vi.fn());
vi.mock('@tauri-apps/api/core', () => ({ invoke }));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn(), save: vi.fn() }));
vi.mock('@tauri-apps/plugin-opener', () => ({ openUrl: vi.fn() }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => {}) }));
// The desktop UI itself is tested elsewhere; here only the choice matters.
vi.mock('./components/Spreadsheet', () => ({ default: () => <div>Desktop UI</div> }));

const IPHONE = 'Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) AppleWebKit/605.1.15';
const MAC = 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15';

/** Render the app as the shell `platform` would load it on a device with `userAgent`. */
function renderOn(platform: string | undefined, userAgent: string, touchPoints: number) {
  window.__UNICEL_PLATFORM__ = platform;
  vi.spyOn(navigator, 'userAgent', 'get').mockReturnValue(userAgent);
  // jsdom has no maxTouchPoints.
  Object.defineProperty(navigator, 'maxTouchPoints', { value: touchPoints, configurable: true });
  invoke.mockImplementation(new FakeBackend().handle);
  render(<App />);
}

afterEach(() => {
  delete window.__UNICEL_PLATFORM__;
  Reflect.deleteProperty(navigator, 'maxTouchPoints');
  vi.restoreAllMocks();
  invoke.mockReset();
});

describe('App chooses the UI from the shell’s platform', () => {
  it('shows the mobile viewer on an iPhone', async () => {
    renderOn('ios', IPHONE, 5);
    expect(await screen.findByText('iPhone • Read-only viewer')).toBeInTheDocument();
    expect(screen.queryByText('Desktop UI')).not.toBeInTheDocument();
  });

  it('shows the mobile viewer on an iPad that reports a Mac user agent', async () => {
    renderOn('ios', MAC, 0);
    expect(await screen.findByText('iPad • Read-only viewer')).toBeInTheDocument();
  });

  it('shows the desktop UI on a Mac, whatever its touch points', () => {
    renderOn('desktop', MAC, 5);
    expect(screen.getByText('Desktop UI')).toBeInTheDocument();
    expect(screen.queryByText(/Read-only viewer/)).not.toBeInTheDocument();
  });

  it('falls back to the user agent in a plain browser', async () => {
    renderOn(undefined, IPHONE, 5);
    expect(await screen.findByText('iPhone • Read-only viewer')).toBeInTheDocument();
  });
});
