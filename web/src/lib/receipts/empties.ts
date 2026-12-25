// A value that a bill or ticket does not have is not shown. Its field ("Add the date") comes with the
// edit mode of the bill (the pencil). KindBody tells the fields inside it which of the two it is.
import { getContext, setContext } from 'svelte';

const KEY = 'bill-empties';
export const setEmpties = (on: () => boolean) => setContext(KEY, on);
/** True: fields without a value show too. Outside a bill they always do. */
export const empties = (): (() => boolean) => getContext(KEY) ?? (() => true);
