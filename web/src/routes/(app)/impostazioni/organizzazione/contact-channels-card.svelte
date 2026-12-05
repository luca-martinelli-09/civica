<script lang="ts">
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import XIcon from '@lucide/svelte/icons/x';
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { slug } from '#lib/slug.js';

	/** I mezzi di contatto (telefono, email, di persona…): l'elenco `contact_channels`. */
	let { list }: { list: Schemas['OptionList'] } = $props();

	let open = $state(false);
	let items = $state<Schemas['OptionItem'][]>([]);
	const active = $derived(list.items.filter((i) => i.active !== false));

	function edit() {
		items = active.map((i) => ({ ...i }));
		open = true;
	}

	// il codice nasce dall'etichetta solo per le voci nuove: quello delle esistenti non cambia
	const save = () =>
		api(`/option-lists/${list.id}`, {
			method: 'PUT',
			body: {
				code: list.code,
				name: list.name,
				items: items
					.filter((i) => i.label.trim())
					.map((i) => ({ ...i, code: i.code || slug(i.label).replaceAll('-', '_') }))
			} satisfies Schemas['OptionListInput']
		});
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.channels_title()}</h2></Card.Title>
		<Card.Description>{m.channels_description()}</Card.Description>
	</Card.Header>
	<Card.Content>
		<div class="flex flex-wrap gap-1">
			{#each active as item (item.code)}<Badge variant="outline">{item.label}</Badge>{/each}
		</div>
	</Card.Content>
	<Card.Footer>
		<Button variant="outline" onclick={edit}>
			<PencilIcon data-icon="inline-start" />
			{m.channels_edit()}
		</Button>
	</Card.Footer>
</Card.Root>

<FormDialog bind:open title={m.channels_title()} onsubmit={save}>
	<Field.FieldGroup>
		<div class="flex flex-col gap-2">
			{#each items as item, i (i)}
				<div class="flex gap-2">
					<Input aria-label={m.fields_list_item({ n: i + 1 })} bind:value={item.label} />
					<Button
						variant="ghost"
						size="icon"
						aria-label={m.fields_list_item_remove()}
						onclick={() => items.splice(i, 1)}
					>
						<XIcon />
					</Button>
				</div>
			{/each}
			<Button
				variant="link"
				class="self-start px-0"
				onclick={() => items.push({ code: '', label: '', active: true })}
			>
				<PlusIcon data-icon="inline-start" />
				{m.fields_list_item_add()}
			</Button>
		</div>
	</Field.FieldGroup>
</FormDialog>
