<script lang="ts">
	import MinusIcon from '@lucide/svelte/icons/minus';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** «Quante persone», fra il minimo e il massimo dello spazio, con − e + da 44 px. */
	let {
		id,
		min = 1,
		max = null,
		party = $bindable(1)
	}: { id: string; min?: number; max?: number | null; party: number } = $props();

	const clamp = (n: number) => Math.min(max ?? Infinity, Math.max(min, Math.round(n) || min));
</script>

<Field.Field>
	<Field.FieldLabel for={id}>{m.booking_party_ask()}</Field.FieldLabel>
	<div class="flex items-center gap-2">
		<Button
			variant="outline"
			size="icon"
			class="size-11"
			aria-label={m.booking_party_less()}
			aria-controls={id}
			disabled={party <= min}
			onclick={() => (party = clamp(party - 1))}
		>
			<MinusIcon />
		</Button>
		<Input
			{id}
			type="number"
			inputmode="numeric"
			{min}
			max={max ?? undefined}
			class="h-11 w-20 text-center tabular-nums"
			bind:value={party}
			onchange={() => (party = clamp(Number(party)))}
		/>
		<Button
			variant="outline"
			size="icon"
			class="size-11"
			aria-label={m.booking_party_more()}
			aria-controls={id}
			disabled={max != null && party >= max}
			onclick={() => (party = clamp(party + 1))}
		>
			<PlusIcon />
		</Button>
	</div>
</Field.Field>
