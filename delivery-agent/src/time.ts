export type Instant = number;

const TIME = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2}):(\d{2})(?:\.(\d{1,3}))?Z$/;

export function parseInstant(text: string): Instant | undefined {
	const m = TIME.exec(text);
	if (m === null) return undefined;
	const part = (i: number): number => Number(m[i]);
	const [year, month, day, hour, minute, second] = [part(1), part(2), part(3), part(4), part(5), part(6)];
	const millis = Number((m[7] ?? '').padEnd(3, '0'));
	const date = new Date(0);
	date.setUTCFullYear(year, month - 1, day);
	date.setUTCHours(hour, minute, second, millis);
	const exact =
		date.getUTCFullYear() === year &&
		date.getUTCMonth() === month - 1 &&
		date.getUTCDate() === day &&
		date.getUTCHours() === hour &&
		date.getUTCMinutes() === minute &&
		date.getUTCSeconds() === second;
	return exact ? date.getTime() : undefined;
}

export function formatInstant(instant: Instant): string {
	const text = new Date(instant).toISOString();
	return instant % 1000 === 0 ? text.replace('.000Z', 'Z') : text;
}
