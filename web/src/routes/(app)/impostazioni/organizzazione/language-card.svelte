<script lang="ts">
	import PageSection from '#lib/components/app/page-section.svelte';
	import { invalidateAll } from '$app/navigation';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { languageNames } from '#lib/language.js';
	import type { Locale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Lingua predefinita dell'ente: email, documenti e interfaccia di chi non ne ha scelta una. */
	let { language }: { language: Schemas['TenantLanguage'] } = $props();
	let error = $state<string | null>(null);

	async function change(default_locale: string) {
		error = null;
		try {
			await api('/tenant/language', {
				method: 'PUT',
				body: { default_locale } satisfies Schemas['TenantLanguageInput']
			});
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
</script>

<PageSection title={m.lang_title()}>
	{#snippet description()}{m.lang_hint()}{/snippet}
	<div class="flex flex-col gap-3">
		{#if error}<ErrorAlert message={error} />{/if}
		<Field.Field class="max-w-xs">
			<Field.FieldLabel for="tenant-locale">{m.lang_default()}</Field.FieldLabel>
			<Choice
				id="tenant-locale"
				items={language.supported.map((l) => ({
					value: l,
					label: languageNames[l as Locale] ?? l
				}))}
				value={language.default_locale}
				onchange={(v) => change(v)}
			/>
		</Field.Field>
	</div>
</PageSection>
