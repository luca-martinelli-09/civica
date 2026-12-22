<script lang="ts">
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { NumberField } from '#lib/components/ui/number-field/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** L'offerta vende un carnet (ingressi contati) o un abbonamento, usabile nelle prenotazioni. */
	let {
		offer,
		rule,
		spaces
	}: { offer: string; rule: Schemas['PassRule'] | null; spaces: Schemas['Space'][] } = $props();

	let open = $state(false);
	let form = $state({ units: null as number | null, days: 90, spaces: [] as string[] });
	const spaceName = (id: string) => spaces.find((s) => s.id === id)?.name ?? id;

	function edit() {
		form = {
			units: rule?.units ?? 10,
			days: rule?.valid_days ?? 90,
			spaces: [...(rule?.space_ids ?? [])]
		};
		open = true;
	}
	const save = () =>
		api(`/offers/${offer}/pass-rule`, {
			method: 'PUT',
			body: {
				units: form.units || null,
				valid_days: form.days,
				space_ids: form.spaces
			} satisfies Schemas['PassRule']
		});
	let confirmation = $state<Confirmation | null>(null);
	const remove = () =>
		(confirmation = {
			title: m.pass_remove(),
			action: m.confirm_yes(),
			run: async () => {
				await api(`/offers/${offer}/pass-rule`, { method: 'PUT', body: null });
				open = false;
			}
		});
</script>

<PageSection title={m.pass_title()}>
	{#snippet action()}
		<Button size="sm" variant="outline" onclick={edit}>{m.tpl_edit()}</Button>
	{/snippet}
	{#snippet description()}{m.pass_description()}{/snippet}
	<p class="text-sm">
		{#if rule}
			{rule.units
				? m.pass_rule_units({ units: rule.units, days: rule.valid_days })
				: m.pass_rule_season({ days: rule.valid_days })}
			·
			{rule.space_ids?.length ? rule.space_ids.map(spaceName).join(', ') : m.pass_all_spaces()}
		{:else}
			<span class="text-muted-foreground">{m.pass_none()}</span>
		{/if}
	</p>
</PageSection>

<FormDialog bind:open title={m.pass_title()} onsubmit={save}>
	<Field.FieldGroup>
		<div class="grid grid-cols-2 gap-4">
			<Field.Field>
				<Field.FieldLabel for="pass-units">{m.pass_units()}</Field.FieldLabel>
				<NumberField id="pass-units" min={1} bind:value={form.units} />
				<Field.FieldDescription>{m.pass_units_hint()}</Field.FieldDescription>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="pass-days">{m.pass_days()}</Field.FieldLabel>
				<NumberField id="pass-days" min={1} required bind:value={form.days} />
			</Field.Field>
		</div>
		<Field.FieldSet>
			<Field.FieldLegend variant="label">{m.pass_spaces()}</Field.FieldLegend>
			<Field.FieldDescription>{m.pass_spaces_hint()}</Field.FieldDescription>
			<div data-slot="checkbox-group" class="flex flex-col">
				{#each spaces.filter((s) => s.active) as s (s.id)}
					<label class="flex min-h-11 items-center gap-3 text-sm">
						<Checkbox
							checked={form.spaces.includes(s.id)}
							onCheckedChange={(on) =>
								(form.spaces = on ? [...form.spaces, s.id] : form.spaces.filter((x) => x !== s.id))}
						/>
						{s.name}
					</label>
				{/each}
			</div>
		</Field.FieldSet>
		{#if rule}
			<Button variant="ghost" class="self-start" onclick={remove}>{m.pass_remove()}</Button>
		{/if}
	</Field.FieldGroup>
</FormDialog>

<ConfirmDialog bind:confirmation />
