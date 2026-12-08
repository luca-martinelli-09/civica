<script lang="ts">
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { kindName } from '#lib/notices.js';
	import { m } from '#lib/paraglide/messages.js';
	import { slug } from '#lib/slug.js';

	let { kinds }: { kinds: Schemas['ConsentKind'][] } = $props();

	let open = $state(false);
	let editing = $state<Schemas['ConsentKind'] | null>(null);
	let form = $state({ name: '', required: false, archived: false });

	function edit(k?: Schemas['ConsentKind']) {
		editing = k ?? null;
		form = { name: k?.name ?? '', required: k?.required ?? false, archived: k?.archived ?? false };
		open = true;
	}

	const save = () =>
		editing
			? api(`/consent-kinds/${editing.code}`, {
					method: 'PUT',
					// vuoto: per un tipo di sempre torna il nome standard
					body: {
						name: form.name.trim() || null,
						required: form.required,
						archived: form.archived
					} satisfies Schemas['ConsentKindChange']
				})
			: api('/consent-kinds', {
					method: 'POST',
					body: {
						code: slug(form.name).replaceAll('-', '_'),
						name: form.name.trim(),
						required: form.required
					} satisfies Schemas['ConsentKindInput']
				});
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.consent_kinds_title()}</h2></Card.Title>
		<Card.Action>
			<Button size="sm" variant="outline" onclick={() => edit()}>
				<PlusIcon data-icon="inline-start" />
				{m.consent_kinds_new()}
			</Button>
		</Card.Action>
	</Card.Header>
	<Card.Content>
		<ul class="flex flex-col divide-y rounded-md border">
			{#each kinds as k (k.code)}
				<li class={['flex flex-wrap items-center gap-3 px-3 py-2', k.archived && 'opacity-60']}>
					<span class="flex-1 font-medium">{kindName(kinds, k.code)}</span>
					{#if k.required}<Badge variant="secondary">{m.consent_kinds_required()}</Badge>{/if}
					{#if k.archived}<Badge variant="outline">{m.consent_kinds_archived()}</Badge>{/if}
					<Button
						variant="ghost"
						size="icon"
						aria-label={m.consent_kinds_edit({ name: kindName(kinds, k.code) })}
						onclick={() => edit(k)}
					>
						<PencilIcon />
					</Button>
				</li>
			{/each}
		</ul>
	</Card.Content>
</Card.Root>

<FormDialog
	bind:open
	title={editing
		? m.consent_kinds_edit({ name: kindName(kinds, editing.code) })
		: m.consent_kinds_new()}
	onsubmit={save}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="kind-name">{m.consent_kinds_name()}</Field.FieldLabel>
			<Input id="kind-name" required={!editing?.builtin} bind:value={form.name} />
			{#if editing?.builtin}
				<Field.FieldDescription>{m.consent_kinds_name_hint()}</Field.FieldDescription>
			{/if}
		</Field.Field>
		<Field.Field orientation="horizontal">
			<Checkbox id="kind-required" bind:checked={form.required} />
			<Field.FieldLabel for="kind-required" class="font-normal">
				{m.consent_kinds_required()}
			</Field.FieldLabel>
		</Field.Field>
		{#if editing}
			<Field.Field orientation="horizontal">
				<Checkbox id="kind-archived" bind:checked={form.archived} />
				<Field.FieldLabel for="kind-archived" class="font-normal">
					{m.consent_kinds_archived()}
				</Field.FieldLabel>
			</Field.Field>
			<Field.FieldDescription>{m.consent_kinds_archived_hint()}</Field.FieldDescription>
		{/if}
	</Field.FieldGroup>
</FormDialog>
