import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, params }) => {
	const [
		detail,
		enrollments,
		types,
		units,
		addons,
		offers,
		prices,
		natures,
		categories,
		plans,
		schedules,
		spaces,
		passRule,
		loanKit,
		kitPending,
		assetCategories,
		seasons,
		membershipTypes,
		teachers
	] = await Promise.all([
		api<Schemas['OfferDetail']>(`/offers/${params.id}`, { fetch }),
		api<Schemas['Enrollment'][]>(`/offers/${params.id}/enrollments`, { fetch }),
		api<Schemas['OfferType'][]>('/offer-types', { fetch }),
		api<Schemas['Unit'][]>('/units', { fetch }),
		api<Schemas['Addon'][]>(`/offers/${params.id}/addons`, { fetch }),
		api<Schemas['Offer'][]>('/offers', { fetch }),
		api<Schemas['OfferPrice'][]>(`/offers/${params.id}/prices`, { fetch }),
		api<Schemas['RevenueNature'][]>('/revenue-natures', { fetch }),
		api<Schemas['RevenueCategory'][]>('/revenue-categories', { fetch }),
		api<Schemas['InstallmentPlan'][]>('/installment-plans', { fetch }),
		api<Schemas['Schedule'][]>(`/offers/${params.id}/schedules`, { fetch }),
		api<Schemas['Space'][]>('/spaces', { fetch }),
		api<Schemas['PassRule'] | null>(`/offers/${params.id}/pass-rule`, { fetch }),
		api<Schemas['LoanKit']>(`/offers/${params.id}/loan-kit`, { fetch }),
		api<Schemas['KitPending'][]>(`/offers/${params.id}/loan-kit/pending`, { fetch }),
		api<Schemas['AssetCategory'][]>('/asset-categories', { fetch }),
		api<Schemas['Season'][]>('/seasons', { fetch }),
		api<Schemas['MembershipType'][]>('/membership-types', { fetch }),
		api<Schemas['Teacher'][]>(`/offers/${params.id}/teachers`, { fetch })
	]);
	return {
		teachers,
		membershipTypes,
		seasons,
		detail,
		enrollments,
		types,
		units,
		addons,
		offers,
		prices,
		natures,
		categories,
		plans,
		schedules,
		spaces,
		passRule,
		loanKit,
		kitPending,
		assetCategories
	};
};
