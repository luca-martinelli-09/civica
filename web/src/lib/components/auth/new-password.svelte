<script lang="ts">
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import AuthCard from './auth-card.svelte';
	import ErrorAlert from './error-alert.svelte';

	/** Scelta di una password con il token del link ricevuto per email (reimpostazione o invito). */
	let {
		endpoint,
		title,
		description,
		submitLabel,
		minLength = 10,
		hint = m.new_password_hint(),
		ondone
	}: {
		endpoint:
			| '/auth/password-reset/confirmation'
			| '/auth/invitation/acceptance'
			| '/platform/invitation/acceptance';
		/** I caratteri minimi (12 per gli operatori della console). */
		minLength?: number;
		hint?: string;
		title: string;
		description: string;
		submitLabel: string;
		ondone: () => void | Promise<void>;
	} = $props();

	const token = page.url.searchParams.get('token');
	let password = $state('');
	let repeat = $state('');
	let pending = $state(false);
	let error = $state<string | null>(token ? null : m.link_missing());
	const mismatch = $derived(repeat.length > 0 && password !== repeat);

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		if (!token || mismatch) return;
		pending = true;
		error = null;
		try {
			await api(endpoint, {
				method: 'POST',
				body: { token, password } satisfies Schemas['NewPasswordRequest']
			});
			await ondone();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		} finally {
			pending = false;
		}
	}
</script>

<AuthCard {title} {description}>
	<form id="new-password" onsubmit={submit}>
		<Field.FieldGroup>
			{#if error}<ErrorAlert message={error} />{/if}
			<Field.Field>
				<Field.FieldLabel for="password">{m.new_password()}</Field.FieldLabel>
				<Input
					id="password"
					type="password"
					autocomplete="new-password"
					minlength={minLength}
					maxlength={200}
					required
					bind:value={password}
					aria-describedby="password-hint"
				/>
				<Field.FieldDescription id="password-hint">{hint}</Field.FieldDescription>
			</Field.Field>
			<Field.Field data-invalid={mismatch ? true : undefined}>
				<Field.FieldLabel for="repeat">{m.new_password_repeat()}</Field.FieldLabel>
				<Input
					id="repeat"
					type="password"
					autocomplete="new-password"
					required
					bind:value={repeat}
					aria-invalid={mismatch ? true : undefined}
				/>
				{#if mismatch}<Field.FieldError>{m.new_password_mismatch()}</Field.FieldError>{/if}
			</Field.Field>
		</Field.FieldGroup>
	</form>
	{#snippet footer()}
		<Button
			type="submit"
			form="new-password"
			class="w-full"
			disabled={pending || !token || mismatch}
		>
			{#if pending}<Spinner data-icon="inline-start" />{/if}
			{submitLabel}
		</Button>
		<Button variant="link" href={resolve('/login')}>{m.back_to_login()}</Button>
	{/snippet}
</AuthCard>
