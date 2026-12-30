import { faultText, report } from './lib/fault.ts';

/** A fault while the page draws: the log gets its message (no digits), and so does the error page. */
export const handleError = ({ error }: { error: unknown }) => {
	report(error);
	return { message: faultText(error) };
};
