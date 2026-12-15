<script lang="ts">
	import * as Field from '#lib/components/ui/field/index.js';
	import * as RadioGroup from '#lib/components/ui/radio-group/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Come si paga, tra i modi ammessi dallo spazio; con uno solo non chiede niente. */
	let {
		methods,
		labels,
		value = $bindable('')
	}: { methods: string[]; labels: Record<string, () => string>; value?: string } = $props();

	$effect(() => {
		if (!methods.includes(value)) value = methods[0] ?? '';
	});
</script>

{#if methods.length > 1}
	<Field.FieldSet>
		<Field.FieldLegend variant="label">{m.booking_pay_how()}</Field.FieldLegend>
		<RadioGroup.Root bind:value class="flex flex-wrap gap-x-6 gap-y-2">
			{#each methods as x (x)}
				<label class="flex min-h-11 items-center gap-2 text-sm">
					<RadioGroup.Item value={x} />
					{labels[x]?.() ?? x}
				</label>
			{/each}
		</RadioGroup.Root>
	</Field.FieldSet>
{:else if methods.length === 0}
	<p class="text-sm">{m.booking_pay_none()}</p>
{/if}
