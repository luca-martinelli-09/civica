<script lang="ts">
	import FileTextIcon from '@lucide/svelte/icons/file-text';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import { api, type Schemas } from '#lib/api.js';
	import Chip from '#lib/components/app/chip.svelte';
	import Choice from '#lib/components/app/choice.svelte';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import DocumentFile from '#lib/components/person/document-file.svelte';
	import DocumentLink from '#lib/components/person/document-link.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { ACCEPT, uploadFile } from '#lib/document-files.js';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import IssuedList from './issued-list.svelte';
	import type { Snippet } from 'svelte';

	/**
	 * I documenti di una persona della famiglia, in una card: quelli emessi dalla segreteria
	 * (da scaricare e, se serve, da firmare) e quelli a scadenza che registra la famiglia
	 * (certificati e simili, poi verificati dalla segreteria). Registrare apre un dialogo, come
	 * nella scheda della persona del back-office.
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
		/** La testata della card (avatar e nome, o un titolo); il pulsante Registra si aggiunge a destra. */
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
		if (file?.[0]) await uploadFile(`/portal/people/${person.id}/documents/${id}/file`, file[0]);
	}
</script>

<section
	id="documenti-{person.id}"
	class="flex scroll-mt-20 flex-col gap-4 rounded-xl bg-card p-5 ring-1 ring-foreground/10 md:p-6"
>
	<header class="flex flex-wrap items-center gap-3">
		<!-- il nome non si taglia per far posto al pulsante: se non ci stanno, il pulsante va sotto -->
		<div class="flex min-w-0 flex-1 basis-56 items-center gap-3">{@render heading()}</div>
		{#if docs.types.length}
			<Button size="sm" variant="outline" onclick={add}>
				<PlusIcon data-icon="inline-start" />
				{m.docs_add()}
			</Button>
		{/if}
	</header>

	{#if issued.length === 0 && registered.length === 0}
		<EmptyState compact title={m.portal_documents_none()} />
	{/if}

	{#if issued.length}
		<div class="flex flex-col gap-2">
			<h3 class="type-label text-muted-foreground">{m.portal_issued_title()}</h3>
			<IssuedList {person} docs={issued} {signer} />
		</div>
	{/if}

	{#if registered.length}
		<div class="flex flex-col gap-2">
			<h3 class="type-label text-muted-foreground">{m.portal_registered_title()}</h3>
			<ul class="-my-2 flex flex-col divide-y">
				{#each registered as d (d.id)}
					<li class="flex items-start gap-3 py-3" class:opacity-60={!d.current}>
						<span
							class="flex size-9 shrink-0 items-center justify-center rounded-lg bg-muted text-muted-foreground"
							aria-hidden="true"><FileTextIcon class="size-4" /></span
						>
						<!-- nome, scadenza e stato in colonna; il file a destra o, se non ci sta, sotto, sempre
							allineato al testo -->
						<span class="flex min-w-0 flex-1 flex-wrap items-center gap-x-3 gap-y-2">
							<span class="flex min-w-0 flex-1 basis-56 flex-col gap-1">
								<span class="truncate font-medium">{d.type_name}</span>
								{#if d.expires_on}
									<span class="text-sm text-muted-foreground">
										{m.portal_doc_until({ date: date(d.expires_on) })}
									</span>
								{/if}
								<span class="flex flex-wrap items-center gap-1.5">
									{#if d.status === 'uploaded'}
										<Chip tone="muted">{m.portal_doc_to_check()}</Chip>
									{/if}
									{#if d.light === 'expired'}
										<Chip tone="danger">{m.portal_doc_expired()}</Chip>
									{:else if d.light === 'expiring'}
										<Chip tone="warning">{m.portal_doc_expiring()}</Chip>
									{:else}
										<Chip tone="success">{m.portal_doc_ok()}</Chip>
									{/if}
								</span>
							</span>
							<span class="flex min-w-0 items-center">
								{#if d.link_url}
									<DocumentLink url={d.link_url} />
								{:else}
									<DocumentFile
										fileName={d.file_name}
										path="/portal/people/{person.id}/documents/{d.id}/file"
										canUpload={d.current && d.status !== 'verified'}
										variant="outline"
									/>
								{/if}
							</span>
						</span>
					</li>
				{/each}
			</ul>
		</div>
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
