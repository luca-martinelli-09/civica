<script lang="ts">
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Verifica in due passaggi dell'operatore: attivazione (QR, codice, codici di recupero) o codice. */
	let { stage, ondone }: { stage: 'setup' | 'challenge'; ondone: () => void } = $props();

	let setup = $state<Schemas['TwoFactorSetup'] | null>(null);
	let recoveryCodes = $state<string[] | null>(null);
	let code = $state('');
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
		try {
			const body = { code } satisfies Schemas['CodeRequest'];
			if (stage === 'setup') {
				const res = await api<Schemas['RecoveryCodes']>('/platform/2fa/confirm', {
					method: 'POST',
					body
				});
				recoveryCodes = res.recovery_codes;
			} else {
				await api('/platform/2fa/verify', { method: 'POST', body });
				ondone();
			}
		} catch (err) {
			fail(err);
		}
	}

	function download() {
		const blob = new Blob([(recoveryCodes ?? []).join('\n') + '\n'], { type: 'text/plain' });
		const link = document.createElement('a');
		link.href = URL.createObjectURL(blob);
		link.download = 'codici-di-recupero-console.txt';
		link.click();
		URL.revokeObjectURL(link.href);
	}
</script>

<Card.Root class="mx-auto w-full max-w-sm">
	<Card.Header>
		<Card.Title><h1>{m.twofa_code_title()}</h1></Card.Title>
		<Card.Description>
			{stage === 'setup' ? m.twofa_scan() : m.twofa_code_description()}
		</Card.Description>
	</Card.Header>
	<Card.Content class="flex flex-col gap-4">
		{#if error}<ErrorAlert message={error} />{/if}
		{#if recoveryCodes}
			<p class="text-sm">{m.twofa_recovery_description()}</p>
			<ul class="grid grid-cols-2 gap-2 rounded-md border p-3 font-mono text-sm">
				{#each recoveryCodes as recovery (recovery)}<li>{recovery}</li>{/each}
			</ul>
			<div class="flex flex-wrap gap-2">
				<Button
					variant="outline"
					onclick={() => navigator.clipboard.writeText((recoveryCodes ?? []).join('\n'))}
				>
					{m.twofa_recovery_copy()}
				</Button>
				<Button variant="outline" onclick={download}>{m.twofa_recovery_download()}</Button>
				<Button onclick={ondone}>{m.twofa_recovery_done()}</Button>
			</div>
		{:else}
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
			<form class="flex flex-col gap-4" onsubmit={submit}>
				<Field.Field>
					<Field.FieldLabel for="op-code">{m.twofa_code_label()}</Field.FieldLabel>
					<Input id="op-code" autocomplete="one-time-code" required bind:value={code} />
				</Field.Field>
				<Button type="submit">{stage === 'setup' ? m.twofa_enable() : m.twofa_verify()}</Button>
			</form>
		{/if}
	</Card.Content>
</Card.Root>
