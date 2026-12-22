<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import ShieldCheckIcon from '@lucide/svelte/icons/shield-check';
	import ShieldAlertIcon from '@lucide/svelte/icons/shield-alert';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import CodeInput from '#lib/components/auth/code-input.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import PasskeysSection from '#lib/components/auth/passkeys-section.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import ConnectedAppsCard from './connected-apps-card.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	/** Passi: stato → QR e codice → codici di recupero (mostrati una volta) → stato. */
	let setup = $state<Schemas['TwoFactorSetup'] | null>(null);
	let recoveryCodes = $state<string[] | null>(null);
	let code = $state('');
	let pending = $state(false);
	let error = $state<string | null>(null);
	let copied = $state(false);

	async function run(action: () => Promise<void>) {
		pending = true;
		error = null;
		try {
			await action();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		} finally {
			pending = false;
		}
	}

	const start = () =>
		run(async () => {
			setup = await api<Schemas['TwoFactorSetup']>('/auth/2fa/setup', { method: 'POST' });
		});

	function submitCode(path: '/auth/2fa/activation' | '/auth/2fa/recovery-codes') {
		run(async () => {
			const res = await api<Schemas['RecoveryCodes']>(path, {
				method: 'POST',
				body: { code } satisfies Schemas['CodeRequest']
			});
			recoveryCodes = res.recovery_codes;
			setup = null;
			code = '';
		});
	}

	// disattivare si conferma: gli errori (codice sbagliato) restano nella finestra
	let confirmation = $state<Confirmation | null>(null);
	const disable = () =>
		(confirmation = {
			title: m.twofa_disable_confirm(),
			detail: m.twofa_disable_detail(),
			run: async () => {
				await api('/auth/2fa/deactivation', {
					method: 'POST',
					body: { code } satisfies Schemas['CodeRequest']
				});
				code = '';
				await invalidateAll();
			}
		});

	/** Stesso codice per due azioni: decide il pulsante premuto. */
	function manage(event: SubmitEvent) {
		event.preventDefault();
		const action = (event.submitter as HTMLButtonElement | null)?.value;
		if (action === 'disable') disable();
		else submitCode('/auth/2fa/recovery-codes');
	}

	async function copyCodes() {
		await navigator.clipboard.writeText((recoveryCodes ?? []).join('\n'));
		copied = true;
	}

	function downloadCodes() {
		const blob = new Blob([(recoveryCodes ?? []).join('\n') + '\n'], { type: 'text/plain' });
		const link = document.createElement('a');
		link.href = URL.createObjectURL(blob);
		link.download = `codici-di-recupero-${data.me.tenant_slug}.txt`;
		link.click();
		URL.revokeObjectURL(link.href);
	}

	async function closeRecovery() {
		recoveryCodes = null;
		copied = false;
		await invalidateAll();
	}
</script>

<svelte:head>
	<title>{m.security_title()} · {data.site.name}</title>
</svelte:head>

<div class="flex flex-col gap-4">
	<PageHeader title={m.security_title()} />

	<!-- contenuto stretto: pochi campi corti, su uno schermo largo resterebbero persi nel vuoto -->
	<div
		class={[
			'mx-auto flex w-full flex-col gap-4',
			data.me.two_factor_setup_required ? 'max-w-xl' : 'max-w-5xl'
		]}
	>
		{#if data.me.two_factor_setup_required && !recoveryCodes}
			<Alert.Root>
				<ShieldAlertIcon />
				<Alert.Description>{m.security_required()}</Alert.Description>
			</Alert.Root>
		{/if}

		<div class={['grid items-start gap-4', !data.me.two_factor_setup_required && 'lg:grid-cols-2']}>
			<PageSection title={m.twofa_title()}>
				{#snippet description()}
					{#if recoveryCodes}
						{m.twofa_on({ count: recoveryCodes.length })}
					{:else if data.twoFactor.enabled}
						{m.twofa_on({ count: data.twoFactor.recovery_codes_left })}
					{:else}
						{m.twofa_off()}
					{/if}
				{/snippet}
				{#if error}<ErrorAlert message={error} />{/if}

				{#if recoveryCodes}
					<Alert.Root>
						<ShieldCheckIcon />
						<Alert.Title>{m.twofa_recovery_title()}</Alert.Title>
						<Alert.Description>{m.twofa_recovery_description()}</Alert.Description>
					</Alert.Root>
					<ul class="grid grid-cols-2 gap-2 rounded-md border p-3 font-mono text-sm">
						{#each recoveryCodes as recovery (recovery)}<li>{recovery}</li>{/each}
					</ul>
					<div class="flex flex-wrap gap-2">
						<Button variant="outline" onclick={copyCodes}>
							{copied ? m.twofa_recovery_copied() : m.twofa_recovery_copy()}
						</Button>
						<Button variant="outline" onclick={downloadCodes}>{m.twofa_recovery_download()}</Button>
						<Button onclick={closeRecovery}>{m.twofa_recovery_done()}</Button>
					</div>
				{:else if setup}
					<div class="flex flex-col gap-4 sm:flex-row sm:items-center">
						<div
							class="w-40 shrink-0 self-center rounded-md bg-white p-2 [&_svg]:h-auto [&_svg]:w-full"
						>
							<!-- SVG generato dal nostro backend dall'indirizzo otpauth: nessun contenuto esterno -->
							<!-- eslint-disable-next-line svelte/no-at-html-tags -->
							{@html setup.qr_svg}
						</div>
						<div class="flex min-w-0 flex-col gap-2 text-sm">
							<p>{m.twofa_scan()}</p>
							<p class="text-muted-foreground">
								{m.twofa_manual()} <code class="block break-all">{setup.secret}</code>
							</p>
						</div>
					</div>
					<form
						id="enable"
						onsubmit={(e) => {
							e.preventDefault();
							submitCode('/auth/2fa/activation');
						}}
					>
						<CodeInput id="code" bind:value={code} invalid={!!error} />
					</form>
					<Button class="self-start" type="submit" form="enable" disabled={pending}>
						{#if pending}<Spinner data-icon="inline-start" />{/if}
						{m.twofa_enable()}
					</Button>
				{:else if !data.twoFactor.enabled}
					<Button class="self-start" onclick={start} disabled={pending}>
						{#if pending}<Spinner data-icon="inline-start" />{/if}
						{m.twofa_start()}
					</Button>
				{:else}
					<form id="manage" class="flex flex-col gap-3" onsubmit={manage}>
						<CodeInput id="manage-code" recovery bind:value={code} hint={m.twofa_confirm_code()} />
						<div class="flex flex-wrap gap-2">
							<Button type="submit" value="regenerate" variant="outline" disabled={pending}>
								{m.twofa_regenerate()}
							</Button>
							{#if !data.twoFactor.mandatory}
								<Button type="submit" value="disable" variant="destructive" disabled={pending}>
									{m.twofa_disable()}
								</Button>
							{/if}
						</div>
						{#if data.twoFactor.mandatory}
							<p class="text-sm text-muted-foreground">{m.twofa_mandatory()}</p>
						{/if}
					</form>
				{/if}
			</PageSection>

			{#if !data.me.two_factor_setup_required}
				<PasskeysSection
					passkeys={data.passkeys}
					base="/auth/passkeys"
					description={m.passkeys_description()}
				/>
			{/if}
		</div>

		{#if !data.me.two_factor_setup_required}
			<ConnectedAppsCard apps={data.apps} />
		{/if}
	</div>
</div>

<ConfirmDialog bind:confirmation />
