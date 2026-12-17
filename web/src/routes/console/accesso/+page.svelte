<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import AuthCard from '#lib/components/auth/auth-card.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { isCancelled, passkeysSupported, signInWithPasskey } from '#lib/passkey.js';
	import KeyRoundIcon from '@lucide/svelte/icons/key-round';
	import ConsoleTwoFactor from './console-two-factor.svelte';

	/** L'accesso alla console: email e password, poi la verifica in due passaggi; o una passkey. */
	let stage = $state<Schemas['OperatorStage'] | null>(null);
	let checked = $state(false);
	$effect(() => {
		api<Schemas['OperatorMe']>('/platform/me')
			.then((me) => {
				if (me.stage === 'active') enter();
				else stage = me.stage;
			})
			.catch(() => (stage = null))
			.finally(() => (checked = true));
	});
	const enter = () => goto(resolve('/console/(area)'));

	let email = $state('');
	let password = $state('');
	let pending = $state(false);
	let error = $state<string | null>(null);
	async function signIn(e: SubmitEvent) {
		e.preventDefault();
		error = null;
		pending = true;
		try {
			const me = await api<Schemas['OperatorMe']>('/platform/login', {
				method: 'POST',
				body: { email, password } satisfies Schemas['OperatorLogin']
			});
			// con la verifica spenta (`OPERATOR_2FA=false`) la sessione è già completa
			if (me.stage === 'active') await enter();
			else stage = me.stage;
		} catch (err) {
			error = err instanceof ApiError ? err.message : m.error_internal();
		} finally {
			pending = false;
		}
	}
	const passkeys = passkeysSupported();
	async function passkeySignIn() {
		error = null;
		pending = true;
		try {
			await signInWithPasskey('/platform/passkeys');
			await enter();
		} catch (err) {
			if (!isCancelled(err)) error = err instanceof ApiError ? err.message : m.error_internal();
		} finally {
			pending = false;
		}
	}
	async function back() {
		await api('/platform/logout', { method: 'POST' });
		stage = null;
		password = '';
	}
</script>

{#if stage === 'setup' || stage === 'challenge'}
	<ConsoleTwoFactor {stage} ondone={enter} onback={back} />
{:else if checked}
	<AuthCard title={m.console_login()} description={m.console_login_hint()}>
		<form id="console-login" onsubmit={signIn}>
			<Field.FieldGroup>
				{#if error}<ErrorAlert title={m.login_failed()} message={error} />{/if}
				<Field.Field data-invalid={error ? true : undefined}>
					<Field.FieldLabel for="op-email">{m.login_email()}</Field.FieldLabel>
					<Input
						id="op-email"
						type="email"
						autocomplete="username"
						required
						bind:value={email}
						aria-invalid={error ? true : undefined}
					/>
				</Field.Field>
				<Field.Field data-invalid={error ? true : undefined}>
					<Field.FieldLabel for="op-password">{m.login_password()}</Field.FieldLabel>
					<Input
						id="op-password"
						type="password"
						autocomplete="current-password"
						required
						bind:value={password}
						aria-invalid={error ? true : undefined}
					/>
				</Field.Field>
			</Field.FieldGroup>
		</form>
		{#snippet footer()}
			<Button type="submit" form="console-login" class="w-full" disabled={pending}>
				{#if pending}<Spinner data-icon="inline-start" />{/if}
				{m.console_enter()}
			</Button>
			{#if passkeys}
				<Button variant="outline" class="w-full" disabled={pending} onclick={passkeySignIn}>
					<KeyRoundIcon data-icon="inline-start" />
					{m.login_passkey()}
				</Button>
			{/if}
		{/snippet}
	</AuthCard>
{/if}
