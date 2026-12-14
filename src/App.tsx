import { useState } from 'react';
import Spreadsheet from './components/Spreadsheet';
import { MobileApp } from './components/mobile/MobileApp';
import { detectAppleDevice } from './hooks/useMobile';

/** Whether this is an iPhone or iPad (the device does not change while the app runs). */
function isAppleMobile(): boolean {
  const { isPhone, isTabletDevice } = detectAppleDevice(
    navigator.userAgent,
    navigator.maxTouchPoints ?? 0
  );
  return isPhone || isTabletDevice;
}

function App() {
  const [mobile] = useState(isAppleMobile);

  // Route to the mobile viewer on iPhone and iPad
  if (mobile) {
    return <MobileApp />;
  }

  // Desktop UI
  return <Spreadsheet />;
}

export default App;
