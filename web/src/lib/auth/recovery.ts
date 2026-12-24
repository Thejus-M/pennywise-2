/** The recovery code as groups that never break. The server writes it with dashes. */
export function groupsOf(code: string): string[] {
	const parts = code.trim().split(/[\s-]+/).filter(Boolean);
	return parts.length > 1 ? parts : (code.trim().match(/.{1,4}/g) ?? []);
}
/** Look-alikes count as the same, by the rule of the server (crates/crypto, parse_to_secret). */
const plain = (s: string) => s.toUpperCase().replace(/[\s-]/g, '').replace(/0/g, 'O').replace(/1/g, 'I').replace(/8/g, 'B');
export const sameGroup = (typed: string, group: string): boolean => !!group && plain(typed) === plain(group);

export function codeText(groups: string[], username: string, at: Date): string {
	return [
		'Pennywise recovery code',
		'',
		groups.join('-'),
		'',
		`Username: ${username}`,
		`Made on: ${at.toDateString()}`,
		'',
		'With this code you can set a new password when you forget the old one',
		'("Forgot the password?" on the log in page). Keep it away from your password.',
		''
	].join('\n');
}
