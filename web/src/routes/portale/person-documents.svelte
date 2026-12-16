<script lang="ts">
	import PaperclipIcon from '@lucide/svelte/icons/paperclip';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import { api, errorText, UserError, type Schemas } from '#lib/api.js';
	import Chip from '#lib/components/app/chip.svelte';
	import Choice from '#lib/components/app/choice.svelte';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { ACCEPT, uploadFile } from '#lib/document-files.js';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { reload } from '#lib/reload.js';
	import { toast } from '#lib/toast.svelte.js';
	import DocumentRow from './document-row.svelte';
	import IssuedList from './issued-list.svelte';
	import type { Snippet } from 'svelte';

	/**
	 * I documenti di una persona della famiglia, in una card: quelli emessi dalla segreteria
	 * (da scaricare e, se serve, da firmare) e quelli a scadenza che registra la famiglia
	 * (certificati e simili, poi verificati dalla segreteria), col pulsante per registrarne uno.
	 * Le righe dei due gruppi sono uguali (`document-row.svelte`).
	 */
	let {
		person,
		docs,
		issued,
		signer,
		heading
	}: {
		person: Schemas['PortalPerson'];
		docs: Schemas['PortalDocuments'];
		issued: Schemas['IssuedDocument'][];
		signer?: string;
		/** La testata della card: avatar e nome, o un titolo. */
		heading: Snippet;
	} = $props();

	const order = { expired: 0, expiring: 1, ok: 2 } as Record<string, number>;
	const registered = $derived(
		docs.documents
			.filter((d) => !d.portal_hidden)
			.sort(
				(a, b) =>
					Number(b.current) - Number(a.current) || (order[a.light] ?? 3) - (order[b.light] ?? 3)
			)
	);

	let open = $state(false);
	let form = $state({ type: '', issued: '', expires: '' });
	let file = $state<FileList | undefined>();
	const type = $derived(docs.types.find((t) => t.id === form.type));
	function add() {
		form = { type: docs.types[0]?.id ?? '', issued: '', expires: '' };
		file = undefined;
		open = true;
	}
	async function save() {
		const { id } = await api<Schemas['DocumentSaved']>(`/portal/people/${person.id}/documents`, {
			method: 'POST',
			body: {
				document_type_id: form.type,
				issued_on: form.issued || null,
				expires_on: type?.has_expiry ? form.expires || null : null
			} satisfies Schemas['DocumentInput']
		});
		if (file?.[0]) await uploadFile(filePath(id), file[0]);
	}

	type Doc = (typeof registered)[number];
	const filePath = (id: string) => `/portal/people/${person.id}/documents/${id}/file`;
	const host = (url: string) => (URL.canParse(url) ? new URL(url).host : url);

	// allegare o sostituire il file di una riga: un solo campo nascosto per tutto l'elenco
	let input = $state<HTMLInputElement | null>(null);
	let target = '';
	let uploading = $state<string | null>(null);
	let error = $state<string | null>(null);
	function pick(id: string) {
		target = id;
		input?.click();
	}
	async function picked() {
		const chosen = input?.files?.[0];
		if (!chosen) return;
		uploading = target;
		error = null;
		try {
			await uploadFile(filePath(target), chosen);
			await reload();
			toast(m.saved());
		} catch (e) {
			error = e instanceof UserError ? e.message : errorText(e);
		} finally {
			uploading = null;
			if (input) input.value = '';
		}
	}
	const canUpload = (d: Doc) => d.current && d.status !== 'verified' && !d.link_url;
	const menu = (d: Doc) =>
		d.link_url || !d.file_name
			? []
			: [
					{ label: m.qx_download(), href: `/api${filePath(d.id)}`, download: true },
					...(canUpload(d)
						? [
								{
									label: m.docs_file_replace(),
									onselect: () => pick(d.id),
									disabled: uploading !== null
								}
							]
						: [])
				];
</script>

<section
	id="documenti-{person.id}"
	class="@container flex scroll-mt-20 flex-col gap-5 rounded-xl bg-card p-5 ring-1 ring-foreground/10 md:p-6"
>
	<header class="flex min-w-0 items-center gap-3">{@render heading()}</header>

	{#if issued.length}
		<div class="flex flex-col gap-1">
			<h3 class="type-label text-muted-foreground">{m.portal_issued_title()}</h3>
			<IssuedList {person} docs={issued} {signer} />
		</div>
	{/if}

	{#if registered.length || docs.types.length}
		<div class="flex flex-col gap-1">
			<div class="flex items-center justify-between gap-3">
				<h3 class="type-label text-muted-foreground">{m.portal_registered_title()}</h3>
				{#if docs.types.length}
					<Button size="sm" variant="outline" onclick={add}>
						<PlusIcon data-icon="inline-start" />
						{m.docs_add()}
					</Button>
				{/if}
			</div>
			{#if error}<ErrorAlert message={error} />{/if}
			<input bind:this={input} type="file" accept={ACCEPT} class="hidden" onchange={picked} />
			{#if registered.length}
				<ul class="flex flex-col divide-y">
					{#each registered as d (d.id)}
						<DocumentRow
							name={d.type_name}
							meta={d.expires_on ? m.portal_doc_until({ date: date(d.expires_on) }) : undefined}
							file={d.link_url ? host(d.link_url) : d.file_name}
							faded={!d.current}
							actions={menu(d)}
						>
							{#snippet status()}
								<!-- uno stato solo, il più urgente: scadenza, poi verifica, poi valido -->
								{#if d.light === 'expired'}
									<Chip tone="danger">{m.portal_doc_expired()}</Chip>
								{:else if d.light === 'expiring'}
									<Chip tone="warning">{m.portal_doc_expiring()}</Chip>
								{:else if d.status === 'uploaded'}
									<Chip tone="muted">{m.portal_doc_to_check()}</Chip>
								{:else}
									<Chip tone="success">{m.portal_doc_ok()}</Chip>
								{/if}
							{/snippet}
							{#snippet action()}
								{#if uploading === d.id}
									<Spinner />
								{:else if d.link_url || d.file_name}
									<Button
										size="sm"
										variant="outline"
										href={d.link_url ?? `/api${filePath(d.id)}`}
										target="_blank"
										rel="noopener noreferrer"
										aria-label={m.money_open_offer({ name: d.type_name })}
									>
										{m.portal_open()}
									</Button>
								{:else if canUpload(d)}
									<Button
										size="sm"
										variant="outline"
										disabled={uploading !== null}
										onclick={() => pick(d.id)}
									>
										<PaperclipIcon data-icon="inline-start" />
										{m.docs_file_attach()}
									</Button>
								{/if}
							{/snippet}
						</DocumentRow>
					{/each}
				</ul>
			{:else}
				<EmptyState compact title={m.portal_documents_none()} />
			{/if}
		</div>
	{:else if !issued.length}
		<EmptyState compact title={m.portal_documents_none()} />
	{/if}
</section>

<FormDialog
	bind:open
	title={m.docs_add()}
	description={`${person.first_name} ${person.last_name} · ${m.portal_documents_hint()}`}
	submitLabel={m.portal_doc_save()}
	onsubmit={save}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="doc-type-{person.id}">{m.docs_type()}</Field.FieldLabel>
			<Choice
				id="doc-type-{person.id}"
				items={docs.types.map((t) => ({ value: t.id, label: t.name }))}
				bind:value={form.type}
			/>
		</Field.Field>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="doc-issued-{person.id}">{m.portal_doc_issued()}</Field.FieldLabel>
				<DatePicker id="doc-issued-{person.id}" bind:value={form.issued} />
			</Field.Field>
			{#if type?.has_expiry}
				<Field.Field>
					<Field.FieldLabel for="doc-expires-{person.id}">{m.portal_doc_expires()}</Field.FieldLabel
					>
					<DatePicker id="doc-expires-{person.id}" required bind:value={form.expires} />
				</Field.Field>
			{/if}
		</div>
		<Field.Field>
			<Field.FieldLabel for="doc-file-{person.id}">{m.docs_file()}</Field.FieldLabel>
			<Input id="doc-file-{person.id}" type="file" accept={ACCEPT} bind:files={file} />
			<Field.FieldDescription>{m.docs_file_hint()}</Field.FieldDescription>
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
