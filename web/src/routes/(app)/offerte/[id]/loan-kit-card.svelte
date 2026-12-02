<script lang="ts">
	import { resolve } from '$app/paths';
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Le categorie di beni che ogni iscritto riceve in prestito, e chi deve ancora riceverle. */
	let {
		offer,
		kit,
		pending,
		categories
	}: {
		offer: string;
		kit: Schemas['LoanKit'];
		pending: Schemas['KitPending'][];
		categories: Schemas['AssetCategory'][];
	} = $props();

	let open = $state(false);
	let chosen = $state<string[]>([]);
	const name = (code: string) => categories.find((c) => c.code === code)?.name ?? code;

	function edit() {
		chosen = [...kit.categories];
		open = true;
	}
	const save = () =>
		api(`/offers/${offer}/loan-kit`, {
			method: 'PUT',
			body: { categories: chosen } satisfies Schemas['LoanKit']
		});
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.loan_kit_title()}</h2></Card.Title>
		<Card.Description>{m.loan_kit_description()}</Card.Description>
	</Card.Header>
	<Card.Content class="flex flex-col gap-3 text-sm">
		{#if kit.categories.length}
			<p>{kit.categories.map(name).join(', ')}</p>
			{#if pending.length}
				<p class="font-medium">{m.loan_kit_pending({ count: pending.length })}</p>
				<ul class="flex flex-col gap-1">
					{#each pending as p (p.enrollment_id)}
						<li>
							<a class="underline" href={resolve('/(app)/persone/[id]', { id: p.person_id })}
								>{p.person_name}</a
							>
							<span class="text-muted-foreground">· {p.missing.join(', ')}</span>
						</li>
					{/each}
				</ul>
			{:else}
				<p class="text-muted-foreground">{m.loan_kit_all_given()}</p>
			{/if}
		{:else}
			<p class="text-muted-foreground">{m.loan_kit_none()}</p>
		{/if}
	</Card.Content>
	<Card.Footer><Button variant="outline" onclick={edit}>{m.tpl_edit()}</Button></Card.Footer>
</Card.Root>

<FormDialog bind:open title={m.loan_kit_title()} onsubmit={save}>
	<Field.FieldSet>
		<Field.FieldLegend variant="label">{m.loan_kit_categories()}</Field.FieldLegend>
		{#each categories.filter((c) => c.active !== false) as c (c.code)}
			<label class="flex min-h-11 items-center gap-3 text-sm">
				<Checkbox
					checked={chosen.includes(c.code)}
					onCheckedChange={(on) =>
						(chosen = on ? [...chosen, c.code] : chosen.filter((x) => x !== c.code))}
				/>
				{c.name}
			</label>
		{/each}
	</Field.FieldSet>
</FormDialog>
