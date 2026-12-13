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
	import KeyRoundIcon from '@lucide/svelte/icons/key-round';
	import { m } from '#lib/paraglide/messages.js';
	import { isCancelled, passkeysSupported, signInWithPasskey } from '#lib/passkey.js';
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { localPath } from '#lib/local-path.js';

	let email = $state('');
	let password = $state('');
	let code = $state('');
	/** Dopo la password giusta, se l'account ha la verifica in due passaggi. */
	// dopo l'accesso con un fornitore esterno, se l'account ha la verifica in due passaggi
	let challenge = $state<string | null>(page.url.searchParams.get('challenge'));
	let pending = $state(false);
	/** Errore di ritorno dall'accesso con un fornitore esterno (`?sso=<codice>`). */
	const ssoError = page.url.searchParams.get('sso');
	let error = $state<string | null>(ssoError ? new ApiError(400, ssoError).message : null);
	let providers = $state<Schemas['SsoProvider'][]>([]);
	onMount(async () => {
		providers = await api<Schemas['SsoProvider'][]>('/auth/sso/providers').catch(() => []);
	});
	const next = localPath(page.url.searchParams.get('next'), page.url.origin);
	/** Dopo l'accesso: la pagina da cui si veniva (per esempio il consenso di un client MCP), solo se di questo sito. */
	// eslint-disable-next-line svelte/no-navigation-without-resolve -- percorso locale controllato da localPath
	const afterLogin = () => goto(next ?? resolve('/(app)'));
	/** Si sa solo nel browser: il pulsante compare dopo il caricamento. */
	let passkeys = $state(false);
	onMount(() => (passkeys = passkeysSupported()));

	async function run(action: () => Promise<void>) {
		pending = true;
		error = null;
		try {
			await action();
		} catch (e) {
			if (isCancelled(e)) return;
			error = e instanceof ApiError ? e.message : m.error_internal();
		} finally {
			pending = false;
		}
	}

	function submitPassword(event: SubmitEvent) {
		event.preventDefault();
		run(async () => {
			const second = await api<Schemas['SecondStep'] | undefined>('/auth/login', {
				method: 'POST',
				body: { email, password } satisfies Schemas['LoginRequest']
			});
			if (second) challenge = second.challenge;
			else await afterLogin();
		});
	}

	const passkeyLogin = () =>
		run(async () => {
			await signInWithPasskey();
			await afterLogin();
		});

	function submitCode(event: SubmitEvent) {
		event.preventDefault();
		run(async () => {
			await api('/auth/2fa/verification', {
				method: 'POST',
				body: { challenge: challenge ?? '', code } satisfies Schemas['VerifyRequest']
			});
			await afterLogin();
		});
	}
</script>

{#if challenge}
	<AuthCard title={m.twofa_code_title()} description={m.twofa_code_description()}>
		<form id="code" onsubmit={submitCode}>
			<Field.FieldGroup>
				{#if error}<ErrorAlert message={error} />{/if}
				<Field.Field data-invalid={error ? true : undefined}>
					<Field.FieldLabel for="otp">{m.twofa_code_label()}</Field.FieldLabel>
					<Input
						id="otp"
						autocomplete="one-time-code"
						inputmode="text"
						required
						bind:value={code}
						aria-invalid={error ? true : undefined}
					/>
				</Field.Field>
			</Field.FieldGroup>
		</form>
		{#snippet footer()}
			<Button type="submit" form="code" class="w-full" disabled={pending}>
				{#if pending}<Spinner data-icon="inline-start" />{/if}
				{m.twofa_verify()}
			</Button>
			<Button variant="link" onclick={() => ((challenge = null), (code = ''), (error = null))}>
				{m.back_to_login()}
			</Button>
		{/snippet}
	</AuthCard>
{:else}
	<AuthCard title={m.login_title()} description={m.login_description()}>
		<form id="login" onsubmit={submitPassword}>
			<Field.FieldGroup>
				{#if error}<ErrorAlert title={m.login_failed()} message={error} />{/if}
				<Field.Field data-invalid={error ? true : undefined}>
					<Field.FieldLabel for="email">{m.login_email()}</Field.FieldLabel>
					<Input
						id="email"
						type="email"
						autocomplete="username"
						required
						bind:value={email}
						aria-invalid={error ? true : undefined}
					/>
				</Field.Field>
				<Field.Field data-invalid={error ? true : undefined}>
					<Field.FieldLabel for="password">{m.login_password()}</Field.FieldLabel>
					<Input
						id="password"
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
			<Button type="submit" form="login" class="w-full" disabled={pending}>
				{#if pending}<Spinner data-icon="inline-start" />{/if}
				{m.login_submit()}
			</Button>
			{#each providers as provider (provider.id)}
				<Button
					variant="outline"
					class="w-full"
					href={`/api/auth/sso/${provider.id}/start?${new URLSearchParams({ next: next ?? '/' })}`}
					data-sveltekit-reload
				>
					{m.login_with({ provider: provider.label })}
				</Button>
			{/each}
			{#if passkeys}
				<Button variant="outline" class="w-full" disabled={pending} onclick={passkeyLogin}>
					<KeyRoundIcon data-icon="inline-start" />
					{m.login_passkey()}
				</Button>
			{/if}
			<div class="flex w-full flex-col items-center gap-1 text-sm">
				<Button variant="link" size="sm" href={resolve('/password-dimenticata')}>
					{m.login_forgot()}
				</Button>
				<Button variant="link" size="sm" href={resolve('/link-di-accesso')}>
					{m.login_magic()}
				</Button>
				{#if page.data.site?.family_signup}
					<Button variant="link" size="sm" href={resolve('/registrati')}>
						{m.login_signup_family()}
					</Button>
				{/if}
			</div>
		{/snippet}
	</AuthCard>
{/if}
