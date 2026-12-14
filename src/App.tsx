import { useState } from 'react';
import Spreadsheet from './components/Spreadsheet';
import { MobileApp } from './components/mobile/MobileApp';
import { currentDevice } from './hooks/useMobile';

/** Whether to show the mobile viewer: on a phone or tablet (see `useMobile`). */
function isMobileDevice(): boolean {
  return currentDevice() !== 'desktop';
}

function App() {
  const [mobile] = useState(isMobileDevice);

  // Route to the mobile viewer on iPhone and iPad
  if (mobile) {
    return <MobileApp />;
  }

  // Desktop UI
  return <Spreadsheet />;
}

export default App;
