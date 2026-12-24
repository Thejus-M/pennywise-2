// Are the amounts hidden now? One answer for every switch and eye, also after the H key.
import { amountsHidden } from './prefs.ts';

export const amounts = $state({ hidden: amountsHidden() });
if (typeof window !== 'undefined') window.addEventListener('pw:amounts', () => (amounts.hidden = amountsHidden()));
