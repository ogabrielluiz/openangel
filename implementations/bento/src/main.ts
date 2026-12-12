import { createClock } from '../../../sdks/typescript/src/core/clock.ts';
import { parseConfig } from './config.ts';
import { startService } from './service.ts';

function log(message: string): void {
	process.stderr.write(`${message}\n`);
}

async function main(): Promise<void> {
	const config = parseConfig(process.env);
	if (!config.ok) {
		log(`configuration error: ${config.error}`);
		process.exit(2);
	}
	const settings = config.value;
	if (settings.origin.kind === 'refused') log(`personal agent origin refused: ${settings.origin.reason}`);
	const service = await startService({ config: settings, clock: createClock(settings.clockOffsetFile), log });
	log(`listening on ${settings.listenHost}:${service.port}`);
	const stop = (): void => void service.stop().finally(() => process.exit(0));
	process.once('SIGTERM', stop);
	process.once('SIGINT', stop);
}

main().catch((error: unknown) => {
	log(`fatal: ${error instanceof Error ? error.message : String(error)}`);
	process.exit(1);
});
