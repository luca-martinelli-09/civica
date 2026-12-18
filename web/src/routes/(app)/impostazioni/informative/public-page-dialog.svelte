<script lang="ts">
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { slug as toSlug } from '#lib/slug.js';

	/** L'indirizzo pubblico delle informative di un tipo: vuoto le toglie dalle pagine pubbliche. */
	let {
		entity,
		kind,
		name,
		slug,
		position,
		onclose
	}: {
		entity: string;
		kind: string;
		name: string;
		slug: string | null;
		position: number;
		onclose: () => void;
	} = $props();

	let open = $state(true);
	// svelte-ignore state_referenced_locally
	let value = $state(slug ?? toSlug(name));
	// svelte-ignore state_referenced_locally
	let order = $state(position);
	$effect(() => {
		if (!open) onclose();
	});

	const save = () =>
		api('/notice-pages', {
			method: 'PUT',
			body: {
				legal_entity_id: entity,
				kind,
				slug: value.trim() || null,
				position: order
			} satisfies Schemas['NoticePageInput']
		});
</script>

<FormDialog bind:open title={m.notices_public_page_title({ name })} onsubmit={save}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="notice-slug">{m.notices_public_slug()}</Field.FieldLabel>
			<Input id="notice-slug" bind:value pattern="[a-z0-9]+(-[a-z0-9]+)*" maxlength={80} />
			<Field.FieldDescription>{m.notices_public_slug_hint()}</Field.FieldDescription>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="notice-position">{m.notices_public_position()}</Field.FieldLabel>
			<Input id="notice-position" type="number" step="1" bind:value={order} class="w-28" />
			<Field.FieldDescription>{m.notices_public_position_hint()}</Field.FieldDescription>
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
