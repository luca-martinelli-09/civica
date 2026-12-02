<script lang="ts">
	import DownloadIcon from '@lucide/svelte/icons/download';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Diritti dell'interessato: tutti i dati della persona in un file, anonimizzazione definitiva. */
	let { person }: { person: Schemas['Person'] } = $props();

	let open = $state(false);
	let confirm = $state('');
	// le schede della pagina tengono dati loro: dopo l'anonimizzazione si ricarica tutto, report compreso
	const reportKey = $derived(`anonimizzata-${person.id}`);
	let report = $state<Schemas['AnonymizeReport'] | null>(null);
	$effect(() => {
		try {
			const saved = sessionStorage.getItem(reportKey);
			if (saved) {
				report = JSON.parse(saved);
				sessionStorage.removeItem(reportKey);
			}
		} catch {
			// senza sessionStorage il report non sopravvive al ricaricamento: la scheda anonima basta
		}
	});
	let error = $state<string | null>(null);
	const fullName = $derived(`${person.first_name} ${person.last_name}`);
	const summary = (rows: Record<string, number>) =>
		Object.entries(rows)
			.map(([table, n]) => `${table} ${n}`)
			.join(', ');

	async function anonymize() {
		error = null;
		try {
			const done = await api<Schemas['AnonymizeReport']>(`/persons/${person.id}/anonymize`, {
				method: 'POST',
				body: { confirm_name: confirm } satisfies Schemas['AnonymizeInput']
			});
			try {
				sessionStorage.setItem(reportKey, JSON.stringify(done));
			} catch {
				// vedi sopra
			}
			location.reload();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
			throw e;
		}
	}
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.privacy_title()}</h2></Card.Title>
		<Card.Description>{m.privacy_hint()}</Card.Description>
	</Card.Header>
	<Card.Content class="flex flex-col gap-3">
		{#if report}
			<Alert.Root>
				<Alert.Title>{m.privacy_done()}</Alert.Title>
				<Alert.Description>
					{m.privacy_deleted({ rows: summary(report.deleted) || '—' })}<br />
					{m.privacy_retained({ rows: summary(report.retained) || '—' })}
				</Alert.Description>
			</Alert.Root>
		{/if}
		<div class="flex flex-wrap gap-2">
			<Button variant="outline" href={`/api/persons/${person.id}/data-export`} download>
				<DownloadIcon data-icon="inline-start" />
				{m.privacy_export()}
			</Button>
			<Button variant="destructive" onclick={() => ((confirm = ''), (open = true))}
				>{m.privacy_anonymize()}</Button
			>
		</div>
	</Card.Content>
</Card.Root>

<FormDialog
	bind:open
	title={m.privacy_anonymize_title({ name: fullName })}
	description={m.privacy_anonymize_hint()}
	submitLabel={m.privacy_anonymize()}
	onsubmit={anonymize}
>
	{#if error}<ErrorAlert message={error} />{/if}
	<Field.Field>
		<Field.FieldLabel for="erase-confirm">{m.privacy_confirm({ name: fullName })}</Field.FieldLabel>
		<Input id="erase-confirm" autocomplete="off" required bind:value={confirm} />
	</Field.Field>
</FormDialog>
