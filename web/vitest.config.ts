import { defineConfig, mergeConfig } from 'vitest/config';
import base from './vite.config.ts';

// Two kinds of test: plain functions, and `*.dom.test.ts` that mounts a real component.
export default mergeConfig(
	base,
	defineConfig({
		test: {
			projects: [
				{ extends: true, test: { name: 'unit', include: ['src/**/*.test.{ts,js}'], exclude: ['src/**/*.dom.test.ts'] } },
				{ extends: true, resolve: { conditions: ['browser'] }, test: { name: 'dom', environment: 'happy-dom', include: ['src/**/*.dom.test.ts'] } }
			]
		}
	})
);
