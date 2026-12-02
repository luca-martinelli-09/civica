<script lang="ts">
	import PlusIcon from '@lucide/svelte/icons/plus';
	import RotateCcwIcon from '@lucide/svelte/icons/rotate-ccw';
	import XIcon from '@lucide/svelte/icons/x';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';

	type Row = { code: string; label: string } & Record<string, string | boolean>;

	let {
		legend,
		id,
		flags,
		inherited,
		inheritedFrom,
		states = $bindable()
	}: {
		legend: string;
		id: string;
		/** Effetti di uno stato: chiave e etichetta. */
		flags: { key: string; label: () => string }[];
		/** Stati che valgono se il tipo non ne ha di propri. */
		inherited: Row[];
		inheritedFrom: string;
		/** null = ereditati. */
		states: Row[] | null;
	} = $props();

	const blank = (): Row => ({
		code: '',
		label: '',
		...Object.fromEntries(flags.map((f) => [f.key, false]))
	});
</script>

<Field.FieldSet>
	<Field.FieldLegend variant="label">{legend}</Field.FieldLegend>
	{#if states === null}
		<Field.FieldDescription>
			{m.states_inherited({ name: inheritedFrom })}: {inherited.map((s) => s.label).join(', ')}
		</Field.FieldDescription>
		<Button
			variant="outline"
			size="sm"
			class="w-fit"
			onclick={() => (states = inherited.map((s) => ({ ...s })))}
		>
			{m.states_customize()}
		</Button>
	{:else}
		<Field.FieldDescription>{m.states_own()}</Field.FieldDescription>
		<ul class="flex flex-col gap-3">
			{#each states as s, i (i)}
				<li class="flex flex-col gap-2 rounded-md border p-3">
					<div class="flex gap-2">
						<Input
							class="w-36 font-mono"
							aria-label={m.states_code()}
							placeholder={m.states_code()}
							required
							bind:value={s.code}
						/>
						<Input
							aria-label={m.states_label()}
							placeholder={m.states_label()}
							required
							bind:value={s.label}
						/>
						<Button
							variant="ghost"
							size="icon"
							aria-label={m.states_remove({ label: s.label || s.code })}
							onclick={() => (states = states!.filter((_, j) => j !== i))}
						>
							<XIcon />
						</Button>
					</div>
					<div class="flex flex-wrap gap-x-4 gap-y-2">
						{#each flags as f (f.key)}
							<Field.Field orientation="horizontal" class="w-auto">
								<Checkbox
									id="{id}-{i}-{f.key}"
									checked={s[f.key] === true}
									onCheckedChange={(on) => (s[f.key] = on)}
								/>
								<Field.FieldLabel for="{id}-{i}-{f.key}" class="font-normal">
									{f.label()}
								</Field.FieldLabel>
							</Field.Field>
						{/each}
					</div>
				</li>
			{/each}
		</ul>
		<div class="flex flex-wrap gap-2">
			<Button variant="outline" size="sm" onclick={() => (states = [...states!, blank()])}>
				<PlusIcon data-icon="inline-start" />
				{m.states_add()}
			</Button>
			<Button variant="ghost" size="sm" onclick={() => (states = null)}>
				<RotateCcwIcon data-icon="inline-start" />
				{m.states_restore()}
			</Button>
		</div>
	{/if}
</Field.FieldSet>
