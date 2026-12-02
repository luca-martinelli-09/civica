<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Le famiglie si registrano da sole dal portale, o le invita la segreteria. */
	let { enabled }: { enabled: boolean } = $props();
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

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.family_signup_title()}</h2></Card.Title>
		<Card.Description>{m.family_signup_hint()}</Card.Description>
	</Card.Header>
	<Card.Content class="flex flex-col gap-3">
		{#if error}<ErrorAlert message={error} />{/if}
		<Field.Field orientation="horizontal">
			<Switch id="family-signup" checked={enabled} onCheckedChange={change} />
			<Field.FieldLabel for="family-signup">{m.family_signup_switch()}</Field.FieldLabel>
		</Field.Field>
		{#if enabled}
			<p class="text-sm text-muted-foreground">
				{m.family_signup_page()}
				<a class="font-mono underline underline-offset-2" href={resolve('/registrati')}
					>/registrati</a
				>
			</p>
		{/if}
	</Card.Content>
</Card.Root>
