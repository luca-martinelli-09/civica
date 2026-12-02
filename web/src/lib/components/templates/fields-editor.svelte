<script lang="ts">
	import PlusIcon from '@lucide/svelte/icons/plus';
	import XIcon from '@lucide/svelte/icons/x';
	import type { Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { slug } from '#lib/slug.js';

	/**
	 * I campi che chi emette il documento scrive (scuola, classe, dirigente…). La chiave nasce
	 * dall'etichetta finché il campo è nuovo; nel testo il campo è `{{ fields.<chiave> }}`.
	 */
	let { fields = $bindable([]) }: { fields: Schemas['TemplateField'][] } = $props();

	// i campi aggiunti qui, la cui chiave segue ancora l'etichetta
	let fresh = $state<number[]>([]);
	const kinds = [
		{ value: 'text', label: m.tpl_field_kind_text() },
		{ value: 'long_text', label: m.tpl_field_kind_long_text() },
		{ value: 'date', label: m.tpl_field_kind_date() },
		{ value: 'number', label: m.tpl_field_kind_number() }
	];

	function keyFor(label: string, index: number) {
		const base = slug(label).replaceAll('-', '_') || 'campo';
		const start = /^[a-z]/.test(base) ? base : `campo_${base}`;
		let key = start;
		for (let n = 2; fields.some((f, i) => i !== index && f.key === key); n++) key = `${start}_${n}`;
		return key;
	}
	function rename(index: number, label: string) {
		fields = fields.map((f, i) =>
			i === index ? { ...f, label, key: fresh.includes(index) ? keyFor(label, i) : f.key } : f
		);
	}
	function add() {
		fresh = [...fresh, fields.length];
		fields = [
			...fields,
			{ key: keyFor('', fields.length), label: '', kind: 'text', required: false }
		];
	}
	function remove(index: number) {
		fields = fields.filter((_, i) => i !== index);
		fresh = fresh.filter((i) => i !== index).map((i) => (i > index ? i - 1 : i));
	}
</script>

<div class="flex flex-col gap-3">
	{#each fields as f, i (i)}
		<div class="flex flex-col gap-2 rounded-md border p-3">
			<div class="grid gap-2 sm:grid-cols-[minmax(0,1fr)_10rem_auto]">
				<Field.Field>
					<Field.FieldLabel for="tf-label-{i}">{m.tpl_field_label()}</Field.FieldLabel>
					<Input
						id="tf-label-{i}"
						required
						value={f.label}
						oninput={(e) => rename(i, e.currentTarget.value)}
					/>
				</Field.Field>
				<Field.Field>
					<Field.FieldLabel for="tf-kind-{i}">{m.tpl_field_kind()}</Field.FieldLabel>
					<Choice
						id="tf-kind-{i}"
						items={kinds}
						value={f.kind}
						onchange={(v) => (fields = fields.map((x, j) => (j === i ? { ...x, kind: v } : x)))}
					/>
				</Field.Field>
				<Button
					variant="ghost"
					size="icon"
					class="self-end"
					aria-label={m.tpl_field_remove({ name: f.label || f.key })}
					onclick={() => remove(i)}
				>
					<XIcon />
				</Button>
			</div>
			<div class="flex flex-wrap items-center justify-between gap-2">
				<Field.Field orientation="horizontal" class="w-fit">
					<Checkbox
						id="tf-required-{i}"
						checked={f.required}
						onCheckedChange={(on) =>
							(fields = fields.map((x, j) => (j === i ? { ...x, required: on === true } : x)))}
					/>
					<Field.FieldLabel for="tf-required-{i}" class="font-normal">
						{m.tpl_field_required()}
					</Field.FieldLabel>
				</Field.Field>
				<code class="text-xs text-muted-foreground">{`{{ fields.${f.key} }}`}</code>
			</div>
		</div>
	{/each}
	<Button variant="outline" class="self-start" onclick={add}>
		<PlusIcon data-icon="inline-start" />
		{m.tpl_field_add()}
	</Button>
</div>
