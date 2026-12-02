<script lang="ts">
	import { resolve } from '$app/paths';
	import MailCheckIcon from '@lucide/svelte/icons/mail-check';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import AuthCard from './auth-card.svelte';
	import ErrorAlert from './error-alert.svelte';

	/** Pagina "mandami un link": reimpostazione della password o accesso senza password. */
	let {
		endpoint,
		title,
		description
	}: { endpoint: '/auth/password-reset' | '/auth/magic-link'; title: string; description: string } =
		$props();

	let email = $state('');
	let sentTo = $state<string | null>(null);
	let pending = $state(false);
	let error = $state<string | null>(null);

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		pending = true;
		error = null;
		try {
			await api(endpoint, { method: 'POST', body: { email } satisfies Schemas['EmailRequest'] });
			sentTo = email;
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		} finally {
			pending = false;
		}
	}
</script>

<AuthCard {title} {description}>
	{#if sentTo}
		<Alert.Root>
			<MailCheckIcon />
			<Alert.Title>{m.email_request_sent_title()}</Alert.Title>
			<Alert.Description>{m.email_request_sent({ email: sentTo })}</Alert.Description>
		</Alert.Root>
	{:else}
		<form id="email-request" onsubmit={submit}>
			<Field.FieldGroup>
				{#if error}<ErrorAlert message={error} />{/if}
				<Field.Field>
					<Field.FieldLabel for="email">{m.login_email()}</Field.FieldLabel>
					<Input id="email" type="email" autocomplete="username" required bind:value={email} />
				</Field.Field>
			</Field.FieldGroup>
		</form>
	{/if}
	{#snippet footer()}
		{#if !sentTo}
			<Button type="submit" form="email-request" class="w-full" disabled={pending}>
				{#if pending}<Spinner data-icon="inline-start" />{/if}
				{m.email_request_send()}
			</Button>
		{/if}
		<Button variant="link" href={resolve('/login')}>{m.back_to_login()}</Button>
	{/snippet}
</AuthCard>
