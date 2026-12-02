<script lang="ts">
	import { resolve } from '$app/paths';
	import MailCheckIcon from '@lucide/svelte/icons/mail-check';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import AuthCard from '#lib/components/auth/auth-card.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	/** Registrazione di una famiglia: arriva per email il link per scegliere la password. */
	let { data }: PageProps = $props();

	let form = $state({ first_name: '', last_name: '', email: '' });
	let sentTo = $state<string | null>(null);
	let pending = $state(false);
	let error = $state<string | null>(null);

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		pending = true;
		error = null;
		try {
			await api('/public/family-signup', {
				method: 'POST',
				body: form satisfies Schemas['FamilySignup']
			});
			sentTo = form.email;
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		} finally {
			pending = false;
		}
	}
</script>

<svelte:head><title>{m.signup_family_title()} · {data.site.name}</title></svelte:head>

<AuthCard
	title={m.signup_family_title()}
	description={data.site.family_signup
		? m.signup_family_description({ name: data.site.name })
		: m.signup_family_closed({ name: data.site.name })}
>
	{#if sentTo}
		<Alert.Root>
			<MailCheckIcon />
			<Alert.Title>{m.email_request_sent_title()}</Alert.Title>
			<Alert.Description>{m.signup_family_sent({ email: sentTo })}</Alert.Description>
		</Alert.Root>
	{:else if data.site.family_signup}
		<form id="family-signup" onsubmit={submit}>
			<Field.FieldGroup>
				{#if error}<ErrorAlert message={error} />{/if}
				<div class="grid gap-4 sm:grid-cols-2">
					<Field.Field>
						<Field.FieldLabel for="su-first">{m.pform_first_name()}</Field.FieldLabel>
						<Input id="su-first" autocomplete="given-name" required bind:value={form.first_name} />
					</Field.Field>
					<Field.Field>
						<Field.FieldLabel for="su-last">{m.pform_last_name()}</Field.FieldLabel>
						<Input id="su-last" autocomplete="family-name" required bind:value={form.last_name} />
					</Field.Field>
				</div>
				<Field.Field>
					<Field.FieldLabel for="su-email">{m.login_email()}</Field.FieldLabel>
					<Input id="su-email" type="email" autocomplete="email" required bind:value={form.email} />
					<Field.FieldDescription>{m.signup_family_email_hint()}</Field.FieldDescription>
				</Field.Field>
			</Field.FieldGroup>
		</form>
	{/if}
	{#snippet footer()}
		{#if !sentTo && data.site.family_signup}
			<Button type="submit" form="family-signup" class="w-full" disabled={pending}>
				{#if pending}<Spinner data-icon="inline-start" />{/if}
				{m.signup_family_submit()}
			</Button>
		{/if}
		<Button variant="link" href={resolve('/login')}>{m.signup_family_have_account()}</Button>
	{/snippet}
</AuthCard>
