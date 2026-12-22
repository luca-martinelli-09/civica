<script lang="ts" module>
	import type { Snippet } from 'svelte';
	import type { State } from '#lib/movements.js';

	/** Una riga di una tabella dei movimenti, nella forma comune a scheda e prima nota. */
	export type MoneyRow<T> = {
		key: string;
		item: T;
		date: string | null;
		/** Chi paga o riceve: solo dove la tabella mostra il soggetto. */
		subject?: { name: string; href?: string } | null;
		title: string;
		subtitle?: string;
		account?: string | null;
		method?: string;
		state?: State | null;
		receipt?: { number: string; href: string } | null;
		amount: number;
		/** Uscite in rosso, giroconti attenuati. */
		tone?: 'out' | 'muted';
		/** Riga annullata: in grigio. */
		muted?: boolean;
	};

	/** Una colonna in più, prima dell'importo (es. pagato e residuo degli addebiti). */
	export type Extra<T> = {
		label: string;
		cell: Snippet<[MoneyRow<T>]>;
		right?: boolean;
		from?: 'lg' | 'xl';
		total?: string;
	};
</script>

<script lang="ts" generics="T">
	import type { ComponentProps } from 'svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { date as formatDate } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import { cn } from '#lib/utils.js';

	/**
	 * La tabella dei movimenti economici, uguale ovunque: data, soggetto, descrizione, conto,
	 * metodo, stato, ricevuta, importo e il menu delle azioni, sopra la tabella condivisa. Le colonne
	 * di contesto (soggetto, conto, ricevuta) si accendono dove servono.
	 */
	let {
		rows,
		label,
		subject = false,
		account = false,
		receipt = false,
		extras = [],
		selected = $bindable(),
		menu,
		details,
		hasDetails,
		detailsLabel,
		total,
		chip,
		empty,
		filtered,
		onclear,
		sorting,
		sortParam,
		defaultSort,
		paged = false
	}: {
		rows: MoneyRow<T>[];
		label: string;
		subject?: boolean;
		account?: boolean;
		receipt?: boolean;
		extras?: Extra<T>[];
		/** Le chiavi spuntate; senza, la tabella non ha caselle. */
		selected?: string[];
		menu?: Snippet<[MoneyRow<T>]>;
		details?: Snippet<[MoneyRow<T>]>;
		hasDetails?: (r: MoneyRow<T>) => boolean;
		detailsLabel?: string;
		/** Il totale degli importi, nella riga in fondo. */
		total?: number;
		/** Etichette sotto la descrizione (tag, centro di costo). */
		chip?: Snippet<[MoneyRow<T>]>;
		empty?: ComponentProps<typeof DataTable>['empty'];
		filtered?: boolean;
		onclear?: () => void;
		/**
		 * Colonne ordinabili (`date`, `subject`, `description`, `account`, `amount`): `server` se
		 * l'ordine lo fa l'API, `local` se lo fa la tabella.
		 */
		sorting?: 'server' | 'local';
		/** Il parametro dell'ordine nell'indirizzo, se la pagina ha due tabelle. */
		sortParam?: string;
		defaultSort?: string;
		/** Elenco a pagine: la casella dell'intestazione tocca solo le righe della pagina. */
		paged?: boolean;
	} = $props();

	type Sorted = Pick<Column<MoneyRow<T>>, 'sort' | 'value'>;
	const by = (name: string, value: (r: MoneyRow<T>) => string | number | null | undefined) =>
		(!sorting ? {} : sorting === 'server' ? { sort: name } : { sort: name, value }) as Sorted;

	type R = MoneyRow<T>;
	const columns = $derived<Column<R>[]>([
		{ label: m.pay_col_date(), cell: date, ...by('data', (r) => r.date) },
		...(subject
			? [
					{
						label: m.money_col_subject(),
						cell: who,
						has: (r: R) => !!r.subject,
						...by('soggetto', (r) => r.subject?.name)
					}
				]
			: []),
		{
			label: m.pay_col_description(),
			cell: what,
			primary: true,
			...by('movimento', (r) => r.title)
		},
		...(account
			? [
					{
						label: m.ledger_account(),
						cell: accountCell,
						from: 'lg' as const,
						...by('conto', (r) => r.account)
					}
				]
			: []),
		{ label: m.pay_col_method(), cell: method, from: 'xl', has: (r) => !!r.method },
		{ label: m.pay_col_status(), cell: state, has: (r) => !!r.state },
		...(receipt
			? [
					{
						label: m.pay_col_receipt(),
						cell: receiptCell,
						from: 'lg' as const,
						has: (r: R) => !!r.receipt
					}
				]
			: []),
		...extras.map((x) => ({ ...x })),
		{
			label: m.pay_col_amount(),
			cell: amount,
			right: true,
			end: true,
			total: total === undefined ? undefined : money(total),
			...by('importo', (r) => r.amount)
		}
	]);
</script>

{#snippet date(r: MoneyRow<unknown>)}<span class="tabular-nums"
		>{r.date ? formatDate(r.date) : '—'}</span
	>{/snippet}

{#snippet who(r: MoneyRow<unknown>)}
	{#if r.subject?.href}
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve() -->
		<a class="underline-offset-4 hover:underline" href={r.subject.href}>{r.subject.name}</a>
	{:else}{r.subject?.name ?? ''}{/if}
{/snippet}

{#snippet what(r: MoneyRow<unknown>)}
	<span class="flex min-w-0 flex-col">
		<span class="font-medium">{r.title}</span>
		{#if r.subtitle}<span class="text-xs text-muted-foreground">{r.subtitle}</span>{/if}
		{#if chip}{@render chip(r as R)}{/if}
	</span>
{/snippet}

{#snippet accountCell(r: MoneyRow<unknown>)}
	{#if r.account}{r.account}{:else}<Badge variant="outline">{m.ledger_no_account()}</Badge>{/if}
{/snippet}

{#snippet method(r: MoneyRow<unknown>)}{r.method ?? ''}{/snippet}

{#snippet state(r: MoneyRow<unknown>)}
	{#if r.state}<Badge variant={r.state.variant}>{r.state.label}</Badge>{/if}
{/snippet}

{#snippet receiptCell(r: MoneyRow<unknown>)}
	{#if r.receipt}
		<Button
			variant="link"
			class="h-auto p-0 text-xs"
			href={r.receipt.href}
			download
			aria-label={m.pay_receipt_download({ number: r.receipt.number })}>{r.receipt.number}</Button
		>
	{/if}
{/snippet}

{#snippet amount(r: MoneyRow<unknown>)}
	<span
		class={cn(
			'font-medium tabular-nums',
			r.tone === 'out' && 'text-destructive',
			r.tone === 'muted' && 'text-muted-foreground'
		)}>{money(r.amount)}</span
	>
{/snippet}

<DataTable
	{rows}
	key={(r) => r.key}
	name={(r) => r.title}
	{label}
	{columns}
	bind:selected
	{menu}
	{details}
	{hasDetails}
	{detailsLabel}
	muted={(r) => !!r.muted}
	showTotals={total !== undefined}
	{empty}
	{filtered}
	{onclear}
	{sortParam}
	{defaultSort}
	{paged}
/>
