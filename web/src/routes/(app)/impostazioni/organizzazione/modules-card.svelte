<script lang="ts">
	import PageSection from '#lib/components/app/page-section.svelte';
	import { invalidateAll } from '$app/navigation';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import SwitchField from '#lib/components/app/switch-field.svelte';
	import { modules } from '#lib/modules.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Le voci del menu che l'ente usa: quelle spente spariscono dal menu di tutti. */
	let { hidden }: { hidden: string[] } = $props();
	let error = $state<string | null>(null);

	async function change(key: string, on: boolean) {
		error = null;
		const next = on ? hidden.filter((h) => h !== key) : [...hidden, key];
		try {
			await api('/tenant/modules', {
				method: 'PUT',
				body: { hidden: next } satisfies Schemas['ModulesSetting']
			});
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
</script>

<PageSection title={m.modules_title()}>
	{#snippet description()}{m.modules_hint()}{/snippet}
	<div class="flex flex-col gap-3">
		{#if error}<ErrorAlert message={error} />{/if}
		<div class="grid gap-3 sm:grid-cols-2">
			{#each modules as mod (mod.key)}
				<SwitchField
					id="module-{mod.key}"
					label={mod.label()}
					checked={!hidden.includes(mod.key)}
					onchange={(on) => change(mod.key, on)}
				/>
			{/each}
		</div>
	</div>
</PageSection>
