<script lang="ts" module>
	import type { Schemas } from '#lib/api.js';
	import { money } from '#lib/revenue.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Un riquadro del riassunto: porta alla sezione della scheda che riassume. */
	export type SummaryTile = {
		label: string;
		value: string;
		sub?: string;
		/** Qualcosa da sistemare (quota scaduta, rate scadute). */
		alert?: boolean;
		/** Niente da mostrare: il valore è la frase «nessun…», in tono minore. */
		empty?: boolean;
		href: string;
	};

	/** Quanto resta da pagare sulle rate non annullate e, di quello, quanto è già scaduto. */
	export type MoneyTotals = { open_cents: number; overdue_cents: number };

	/** I totali di `MoneyTotals` dagli addebiti con le rate. */
	export function chargeTotals(charges: Schemas['Charge'][]): MoneyTotals {
		const today = todayIso();
		const open = charges
			.filter((c) => !c.cancelled)
			.flatMap((c) => c.installments.filter((i) => !i.cancelled && i.paid_cents < i.amount_cents));
		const left = (list: typeof open) => list.reduce((s, i) => s + i.amount_cents - i.paid_cents, 0);
		return { open_cents: left(open), overdue_cents: left(open.filter((i) => i.due_date < today)) };
	}

	/** Il riquadro dei pagamenti: quanto resta da pagare e quanto è già scaduto. */
	export function moneyTile({ open_cents, overdue_cents }: MoneyTotals, href: string): SummaryTile {
		return {
			label: m.person_tab_payments(),
			value: money(open_cents),
			sub: overdue_cents > 0 ? `${m.pay_sum_overdue()} ${money(overdue_cents)}` : m.pay_sum_open(),
			alert: overdue_cents > 0,
			href
		};
	}
</script>

<script lang="ts">
	import { api } from '#lib/api.js';
	import { dateTime, today as todayIso } from '#lib/format.js';

	/**
	 * Il riassunto della panoramica di una persona o di un'organizzazione: un riquadro cliccabile
	 * per sezione (tesseramento, attività, pagamenti…) e, in fondo, l'ultima modifica del registro.
	 */
	let { party, tiles, changesHref }: { party: string; tiles: SummaryTile[]; changesHref: string } =
		$props();

	// l'ultima voce del registro: la stessa chiamata della sezione, letta solo qui
	let last = $state<Schemas['ActivityEntry'] | null | undefined>(undefined);
	$effect(() => {
		const id = party;
		last = undefined;
		let stale = false;
		api<Schemas['ActivityPage']>(`/parties/${id}/activity`)
			.then((page) => !stale && (last = page.items[0] ?? null))
			// senza il permesso o in errore il riquadro dice solo «nessuna modifica»
			.catch(() => !stale && (last = null));
		return () => (stale = true);
	});
	const all = $derived<SummaryTile[]>([
		...tiles,
		{
			label: m.party_tab_changes(),
			value: last ? dateTime(last.at) : last === null ? m.activity_empty() : '…',
			empty: !last,
			sub: last?.author ?? undefined,
			href: changesHref
		}
	]);
</script>

<nav
	aria-label={m.person_tab_overview()}
	class="grid grid-cols-2 gap-3 sm:gap-4 lg:grid-cols-[repeat(auto-fit,minmax(13rem,1fr))] [&>*:last-child:nth-child(odd)]:col-span-2 lg:[&>*:last-child:nth-child(odd)]:col-span-1"
>
	{#each all as t (t.label)}
		<!-- eslint-disable svelte/no-navigation-without-resolve -- href da resolve() della pagina -->
		<a
			href={t.href}
			data-sveltekit-replacestate
			class={[
				'group flex min-w-0 flex-col gap-1 rounded-xl bg-card p-4 ring-1 transition-shadow outline-none hover:ring-foreground/25 focus-visible:ring-[3px] focus-visible:ring-ring',
				t.alert ? 'ring-destructive/40' : 'ring-foreground/10'
			]}
		>
			<span class="text-sm text-muted-foreground">{t.label}</span>
			<span
				class={[
					'line-clamp-2 leading-snug tabular-nums',
					t.empty ? 'pt-0.5 text-sm text-muted-foreground' : 'text-lg font-semibold'
				]}>{t.value}</span
			>
			{#if t.sub}
				<span
					class={[
						'line-clamp-2 text-sm',
						t.alert ? 'font-medium text-destructive' : 'text-muted-foreground'
					]}>{t.sub}</span
				>
			{/if}
		</a>
		<!-- eslint-enable svelte/no-navigation-without-resolve -->
	{/each}
</nav>
