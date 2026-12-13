<script lang="ts">
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import AuthCard from '#lib/components/auth/auth-card.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import RecoveryCodesList from '../recovery-codes-list.svelte';

	/** Verifica in due passaggi dell'operatore: attivazione (QR, codice, codici di recupero) o codice. */
	let {
		stage,
		ondone,
		onback
	}: { stage: 'setup' | 'challenge'; ondone: () => void; onback: () => void } = $props();

	let setup = $state<Schemas['TwoFactorSetup'] | null>(null);
	let recoveryCodes = $state<string[] | null>(null);
	let code = $state('');
	let pending = $state(false);
	let error = $state<string | null>(null);
	const fail = (e: unknown) => (error = e instanceof ApiError ? e.message : m.error_internal());

	$effect(() => {
		if (stage === 'setup')
			api<Schemas['TwoFactorSetup']>('/platform/2fa/setup')
				.then((s) => (setup = s))
				.catch(fail);
	});

	async function submit(e: SubmitEvent) {
		e.preventDefault();
		error = null;
		pending = true;
		try {
			const body = { code } satisfies Schemas['CodeRequest'];
			if (stage === 'setup') {
				const res = await api<Schemas['RecoveryCodes']>('/platform/2fa/confirmation', {
					method: 'POST',
					body
				});
				recoveryCodes = res.recovery_codes;
			} else {
				await api('/platform/2fa/verification', { method: 'POST', body });
				ondone();
			}
		} catch (err) {
			fail(err);
		} finally {
			pending = false;
		}
	}
</script>

{#if recoveryCodes}
	<AuthCard title={m.twofa_recovery_title()} description={m.twofa_recovery_description()}>
		<RecoveryCodesList codes={recoveryCodes} />
		{#snippet footer()}
			<Button class="w-full" onclick={ondone}>{m.twofa_recovery_done()}</Button>
		{/snippet}
	</AuthCard>
{:else}
	<AuthCard
		title={m.twofa_code_title()}
		description={stage === 'setup' ? m.twofa_scan() : m.twofa_code_description()}
	>
		<div class="flex flex-col gap-4">
			{#if setup}
				<div class="mx-auto w-48 rounded-md bg-white p-2 [&_svg]:h-auto [&_svg]:w-full">
					<!-- SVG generato dal nostro backend dall'indirizzo otpauth: nessun contenuto esterno -->
					<!-- eslint-disable-next-line svelte/no-at-html-tags -->
					{@html setup.qr_svg}
				</div>
				<p class="text-sm text-muted-foreground">
					{m.twofa_manual()} <code class="break-all">{setup.secret}</code>
				</p>
			{/if}
			<form id="op-code-form" onsubmit={submit}>
				<Field.FieldGroup>
					{#if error}<ErrorAlert message={error} />{/if}
					<Field.Field data-invalid={error ? true : undefined}>
						<Field.FieldLabel for="op-code">{m.twofa_code_label()}</Field.FieldLabel>
						<Input
							id="op-code"
							autocomplete="one-time-code"
							required
							bind:value={code}
							aria-invalid={error ? true : undefined}
						/>
					</Field.Field>
				</Field.FieldGroup>
			</form>
		</div>
		{#snippet footer()}
			<Button type="submit" form="op-code-form" class="w-full" disabled={pending}>
				{#if pending}<Spinner data-icon="inline-start" />{/if}
				{stage === 'setup' ? m.twofa_enable() : m.twofa_verify()}
			</Button>
			<Button variant="link" onclick={onback}>{m.back_to_login()}</Button>
		{/snippet}
	</AuthCard>
{/if}
