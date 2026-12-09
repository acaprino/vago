// Vago on Imago's shell: its identity, accent and screens. The frame, title bar, palette, notices
// and window behaviour come from @acaprino/imago; every visual control comes from @acaprino/sigrid.
import '@acaprino/sigrid/styles.css';
import { defineApp, startApp } from '@acaprino/imago';
import { Vago } from './screens/vago.tsx';

const VAGO = defineApp({
  id: 'vago',
  name: 'Vago',
  lang: 'en',
  // design-check-ignore-next-line color-value: the one colour an app gives, Vago's coral hue
  accent: '#FF9A76',
  storage: { scheme: 'vago.theme', zoom: 'vago.zoom', sidebar: 'vago.sidebar' },
});

startApp(VAGO, document.getElementById('app')!, <Vago />);
