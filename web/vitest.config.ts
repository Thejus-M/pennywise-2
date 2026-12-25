import { defineConfig, mergeConfig } from 'vitest/config';
import base from './vite.config.ts';

// The password key is slow to make on purpose: on a busy PC a test needs more than the usual 5 s.
// Two kinds of test: plain functions, and `*.dom.test.ts` that mounts a real component.
export default mergeConfig(
	base,
	defineConfig({
		test: {
			// happy-dom rejects a promise nobody holds when Svelte stops a transition. No browser shows it, and
			// it made a run fail in which every test passed. Every other loose error still fails the run.
			onUnhandledError: (e) => (e.name === 'AbortError' && e.message === 'The animation was canceled.' ? false : undefined),
			projects: [
				{ extends: true, test: { name: 'unit', testTimeout: 30_000, include: ['src/**/*.test.{ts,js}'], exclude: ['src/**/*.dom.test.ts'] } },
				{ extends: true, resolve: { conditions: ['browser'] }, test: { name: 'dom', testTimeout: 30_000, environment: 'happy-dom', include: ['src/**/*.dom.test.ts'] } }
			]
		}
	})
);
