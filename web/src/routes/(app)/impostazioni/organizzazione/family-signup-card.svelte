<script lang="ts">
	import PageSection from '#lib/components/app/page-section.svelte';
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import SwitchField from '#lib/components/app/switch-field.svelte';
	import { m } from '#lib/paraglide/messages.js';

	/** Le famiglie si registrano da sole dal portale, o le invita la segreteria. */
	let { enabled, customize = true }: { enabled: boolean; customize?: boolean } = $props();
	let error = $state<string | null>(null);

	async function change(on: boolean) {
		error = null;
		try {
			await api('/tenant/family-signup', {
				method: 'PUT',
				body: { enabled: on } satisfies Schemas['FamilySignupSetting']
			});
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
</script>

<PageSection title={m.family_signup_title()}>
	{#snippet description()}{m.family_signup_hint()}{/snippet}
	<div class="flex flex-col gap-3">
		{#if error}<ErrorAlert message={error} />{/if}
		<SwitchField
			id="family-signup"
			label={m.family_signup_switch()}
			checked={enabled}
			onchange={change}
		/>
		{#if enabled}
			<p class="text-sm text-muted-foreground">
				{m.family_signup_page()}
				<a class="font-mono underline underline-offset-2" href={resolve('/registrati')}
					>/registrati</a
				>
			</p>
		{/if}
		{#if customize}
			<Button
				variant="outline"
				class="self-start"
				href={resolve('/(app)/impostazioni/registrazione')}
			>
				{m.family_signup_customize()}
			</Button>
		{/if}
	</div>
</PageSection>
