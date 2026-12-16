<script lang="ts">
	import {
		BlossomColorPicker,
		hexToHsl,
		lightnessToSliderValue
	} from '@dayflow/blossom-color-picker';
	import '@dayflow/blossom-color-picker/styles.css';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import * as Popover from '#lib/components/ui/popover/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { contrast } from '#lib/site-theme.js';
	import { cn } from '#lib/utils.js';

	/** Scelta di un colore `#rrggbb`: il fiore di Blossom, con i valori esatti sotto. I campi sono
	 * nostri e non quelli del suo `ChromePicker`, che passano da HSL arrotondato e cambiano il codice
	 * scritto. L'`id` va sul pulsante, che riceve l'etichetta. */
	let {
		value = $bindable(),
		id,
		disabled = false,
		onchange,
		class: className,
		...rest
	}: {
		value: string;
		id?: string;
		disabled?: boolean;
		onchange?: (value: string) => void;
		class?: string;
		'aria-invalid'?: boolean;
	} = $props();

	let open = $state(false);
	let bloom: BlossomColorPicker | undefined;
	// il fiore avvisa anche quando lo si aggiorna da qui: in quel caso vale il valore scritto
	let typing = false;

	// con il nero puro uno dei due arriva sempre almeno a 4,5:1
	const ink = $derived(
		contrast(value, '#ffffff') >= contrast(value, '#000000') ? '#ffffff' : '#000000'
	);
	const channels = $derived([1, 3, 5].map((i) => parseInt(value.slice(i, i + 2), 16)));

	function set(hex: string) {
		value = hex.toLowerCase();
		onchange?.(value);
	}
	function petal(hex: string) {
		const { h, s, l } = hexToHsl(hex);
		return {
			hue: h,
			saturation: lightnessToSliderValue(l),
			lightness: l,
			originalSaturation: s,
			alpha: 100,
			layer: 'outer' as const
		};
	}
	function type(hex: string) {
		set(hex);
		typing = true;
		bloom?.setValue(petal(hex));
		typing = false;
	}
	function typeHex(event: Event & { currentTarget: HTMLInputElement }) {
		const hex = event.currentTarget.value.trim().replace(/^#?/, '#');
		if (/^#[0-9a-f]{6}$/i.test(hex)) type(hex);
	}
	function typeChannel(index: number, event: Event & { currentTarget: HTMLInputElement }) {
		const n = event.currentTarget.valueAsNumber;
		if (!Number.isInteger(n) || n < 0 || n > 255) return;
		const next = channels.with(index, n);
		type('#' + next.map((c) => c.toString(16).padStart(2, '0')).join(''));
	}

	function mount(node: HTMLElement) {
		const picker = new BlossomColorPicker(node, {
			defaultValue: petal(value),
			initialExpanded: true,
			collapsible: false,
			showCoreColor: true,
			adaptivePositioning: false,
			onChange: (color) => {
				if (!typing) set(color.hex);
			}
		});
		bloom = picker;
		return () => {
			picker.destroy();
			bloom = undefined;
		};
	}
</script>

<Popover.Root bind:open>
	<Popover.Trigger {id} {disabled} {...rest}>
		{#snippet child({ props })}
			<Button
				{...props}
				variant="outline"
				class={cn('w-fit font-mono', className)}
				style="background: {value}; color: {ink}"
			>
				{value}
			</Button>
		{/snippet}
	</Popover.Trigger>
	<Popover.Content align="start" class="w-72" aria-label={m.color_picker()}>
		<div class="bloom flex h-48 items-center justify-center" {@attach mount}></div>
		<div class="grid grid-cols-[1.6fr_1fr_1fr_1fr] gap-2">
			<label class="flex flex-col gap-1 text-center text-xs text-muted-foreground">
				<Input
					class="px-1 text-center font-mono text-foreground"
					maxlength={7}
					spellcheck={false}
					{value}
					oninput={typeHex}
					onblur={(e) => (e.currentTarget.value = value)}
				/>
				HEX
			</label>
			{#each ['R', 'G', 'B'] as name, i (name)}
				<label class="flex flex-col gap-1 text-center text-xs text-muted-foreground">
					<Input
						class="[appearance:textfield] px-1 text-center font-mono text-foreground [&::-webkit-inner-spin-button]:appearance-none"
						type="number"
						min={0}
						max={255}
						value={channels[i]}
						oninput={(e) => typeChannel(i, e)}
						onblur={(e) => (e.currentTarget.value = String(channels[i]))}
					/>
					{name}
				</label>
			{/each}
		</div>
	</Popover.Content>
</Popover.Root>

<style>
	.bloom {
		--bcp-surface: var(--popover);
		--bcp-track: var(--muted);
		--bcp-handle-border: var(--popover);
		--bcp-focus-ring: var(--ring);
		--bcp-focus-ring-gap: var(--popover);
	}
</style>
